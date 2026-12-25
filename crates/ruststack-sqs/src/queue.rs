use crate::types::{
    BatchErrorEntry, ChangeMessageVisibilityBatchEntry, DeleteMessageBatchEntry,
    MessageAttributeValue, QueueAttributes, QueueSnapshot, SendMessageBatchEntry,
    SendMessageBatchResultEntry, SqsMessage, SqsMessageSnapshot, SqsSnapshot,
};
use base64::Engine;
use chrono::Utc;
use dashmap::DashMap;
use md5::{Digest, Md5};
use parking_lot::Mutex;
use ruststack_core::RustStackError;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

pub struct QueueState {
    pub name: String,
    pub url: String,
    pub arn: String,
    pub attributes: QueueAttributes,
    pub messages: VecDeque<SqsMessage>,
    pub in_flight: HashMap<String, SqsMessage>,
    pub dedup_cache: HashMap<String, Instant>,
    pub sequence_counter: u64,
    pub notify: Arc<Notify>,
    pub tags: HashMap<String, String>,
}

impl QueueState {
    pub fn new(
        name: String,
        account_id: &str,
        region: &str,
        attributes: QueueAttributes,
        url: String,
    ) -> Self {
        let arn = format!("arn:aws:sqs:{}:{}:{}", region, account_id, name);
        Self {
            name,
            url,
            arn,
            attributes,
            messages: VecDeque::new(),
            in_flight: HashMap::new(),
            dedup_cache: HashMap::new(),
            sequence_counter: 0,
            notify: Arc::new(Notify::new()),
            tags: HashMap::new(),
        }
    }

    fn purge(&mut self) {
        self.messages.clear();
        self.in_flight.clear();
        self.dedup_cache.clear();
    }
}

pub struct SqsEngine {
    queues: DashMap<String, Arc<Mutex<QueueState>>>,
    account_id: String,
    region: String,
}

impl SqsEngine {
    pub fn new(account_id: String, region: String) -> Self {
        Self {
            queues: DashMap::new(),
            account_id,
            region,
        }
    }

    const DEFAULT_URL_BASE: &str = "http://localhost:4566";

    #[optimize(speed)]
    fn calculate_md5(data: &str) -> String {
        let mut hasher = Md5::new();
        hasher.update(data.as_bytes());
        hex::encode(hasher.finalize())
    }

    /// MD5OfMessageAttributes: SQS's canonical message-attribute digest
    /// (attributes sorted by name; for each, 4-byte big-endian length +
    /// name, then length + DataType, then transport type 1 = String /
    /// 2 = Binary, then length + value bytes). Returned by SendMessage /
    /// SendMessageBatch whenever the message carries attributes.
    #[optimize(speed)]
    pub fn calculate_message_attributes_md5(
        attrs: &HashMap<String, MessageAttributeValue>,
    ) -> String {
        let mut hasher = Md5::new();
        let mut names: Vec<&String> = attrs.keys().collect();
        names.sort();
        for name in names {
            let value = &attrs[name];
            hasher.update((name.len() as u32).to_be_bytes());
            hasher.update(name.as_bytes());
            hasher.update((value.data_type.len() as u32).to_be_bytes());
            hasher.update(value.data_type.as_bytes());
            if let Some(s) = &value.string_value {
                hasher.update([1u8]);
                hasher.update((s.len() as u32).to_be_bytes());
                hasher.update(s.as_bytes());
            } else if let Some(b) = &value.binary_value {
                hasher.update([2u8]);
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(b)
                    .unwrap_or_default();
                hasher.update((bytes.len() as u32).to_be_bytes());
                hasher.update(&bytes);
            }
        }
        hex::encode(hasher.finalize())
    }

    /// Queue URL for `name` as seen from `url_base` (the requesting
    /// client's Host header), so SDKs pointed at any emulator host/port
    /// keep working against the URLs CreateQueue/GetQueueUrl return.
    fn url_for(&self, url_base: Option<&str>, name: &str) -> String {
        let base = url_base.unwrap_or(Self::DEFAULT_URL_BASE);
        format!(
            "{}/{}/{}",
            base.trim_end_matches('/'),
            self.account_id,
            name
        )
    }

    #[optimize(speed)]
    pub fn resolve_queue_name(&self, queue_identifier: &str) -> String {
        // queue_identifier can be full URL or queue name or ARN (arn:aws:sqs:us-east-1:000000000000:my-queue)
        let clean = queue_identifier.trim_end_matches('/');
        if let Some(pos) = clean.rfind(':') {
            if clean.starts_with("arn:aws:sqs:") {
                return clean[pos + 1..].to_string();
            }
        }
        if let Some(pos) = clean.rfind('/') {
            clean[pos + 1..].to_string()
        } else {
            clean.to_string()
        }
    }

    fn parse_redrive_policy(policy_str: &str) -> Option<(String, u32)> {
        let val: serde_json::Value = serde_json::from_str(policy_str).ok()?;
        let arn = val
            .get("deadLetterTargetArn")
            .and_then(|v| v.as_str())?
            .to_string();
        let max_count = val.get("maxReceiveCount").and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        })? as u32;
        Some((arn, max_count))
    }

    #[optimize(speed)]
    fn process_expired_in_flight(&self, state: &mut QueueState) {
        let now = Instant::now();
        let mut expired_keys = Vec::new();

        for (handle, msg) in state.in_flight.iter() {
            if now >= msg.visible_at {
                expired_keys.push(handle.clone());
            }
        }

        let redrive = state
            .attributes
            .redrive_policy
            .as_deref()
            .and_then(Self::parse_redrive_policy);

        for handle in expired_keys {
            if let Some(msg) = state.in_flight.remove(&handle) {
                if let Some((ref dlq_arn, max_count)) = redrive {
                    if msg.receive_count >= max_count {
                        // Route to DLQ!
                        let dlq_name = self.resolve_queue_name(dlq_arn);
                        if let Some(dlq_entry) = self.queues.get(&dlq_name) {
                            let mut dlq_state = dlq_entry.lock();
                            dlq_state.messages.push_back(msg);
                            dlq_state.notify.notify_waiters();
                            continue;
                        }
                    }
                }
                state.messages.push_front(msg);
            }
        }
    }

    pub fn create_queue(
        &self,
        name: &str,
        attributes: Option<HashMap<String, String>>,
        url_base: Option<&str>,
    ) -> Result<String, RustStackError> {
        let mut queue_attrs = QueueAttributes::default();
        if name.ends_with(".fifo") {
            queue_attrs.is_fifo = true;
        }

        if let Some(attrs) = attributes {
            for (k, v) in attrs {
                match k.as_str() {
                    "VisibilityTimeout" => {
                        queue_attrs.visibility_timeout = v.parse().unwrap_or(30);
                    }
                    "DelaySeconds" => {
                        queue_attrs.delay_seconds = v.parse().unwrap_or(0);
                    }
                    "ReceiveMessageWaitTimeSeconds" => {
                        queue_attrs.receive_wait_time_seconds = v.parse().unwrap_or(0);
                    }
                    "MaximumMessageSize" => {
                        queue_attrs.max_message_size = v.parse().unwrap_or(262144);
                    }
                    "MessageRetentionPeriod" => {
                        queue_attrs.message_retention_period = v.parse().unwrap_or(345600);
                    }
                    "FifoQueue" => {
                        queue_attrs.is_fifo = v.eq_ignore_ascii_case("true");
                    }
                    "ContentBasedDeduplication" => {
                        queue_attrs.content_based_deduplication = v.eq_ignore_ascii_case("true");
                    }
                    "RedrivePolicy" => {
                        queue_attrs.redrive_policy = Some(v);
                    }
                    _ => {}
                }
            }
        }

        if self.queues.contains_key(name) {
            let q = self.queues.get(name).unwrap();
            let state = q.lock();
            return Ok(self.url_for(url_base, &state.name));
        }

        let url = self.url_for(url_base, name);
        let state = QueueState::new(
            name.to_string(),
            &self.account_id,
            &self.region,
            queue_attrs,
            url.clone(),
        );
        let url = state.url.clone();
        self.queues
            .insert(name.to_string(), Arc::new(Mutex::new(state)));

        Ok(url)
    }

    pub fn delete_queue(&self, queue_id: &str) -> Result<(), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        self.queues.remove(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist for this wsdl version.",
            )
        })?;
        Ok(())
    }

    pub fn get_queue_url(
        &self,
        queue_name: &str,
        url_base: Option<&str>,
    ) -> Result<String, RustStackError> {
        let name = self.resolve_queue_name(queue_name);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist for this wsdl version.",
            )
        })?;
        let state = q.lock();
        Ok(self.url_for(url_base, &state.name))
    }

    pub fn list_queues(
        &self,
        prefix: Option<&str>,
        url_base: Option<&str>,
    ) -> Result<Vec<String>, RustStackError> {
        let mut urls = Vec::new();
        for item in self.queues.iter() {
            let state = item.value().lock();
            if let Some(p) = prefix {
                if state.name.starts_with(p) {
                    urls.push(self.url_for(url_base, &state.name));
                }
            } else {
                urls.push(self.url_for(url_base, &state.name));
            }
        }
        urls.sort();
        Ok(urls)
    }

    pub fn list_dead_letter_source_queues(
        &self,
        queue_id: &str,
    ) -> Result<Vec<String>, RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let target_q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;
        let target_arn = target_q.lock().arn.clone();

        let mut sources = Vec::new();
        for item in self.queues.iter() {
            let state = item.value().lock();
            if let Some(ref policy_str) = state.attributes.redrive_policy {
                if let Some((ref dlq_arn, _)) = Self::parse_redrive_policy(policy_str) {
                    if dlq_arn == &target_arn {
                        sources.push(state.url.clone());
                    }
                }
            }
        }
        sources.sort();
        Ok(sources)
    }

    pub fn get_queue_attributes(
        &self,
        queue_id: &str,
        attribute_names: &[String],
    ) -> Result<HashMap<String, String>, RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;

        let mut state = q.lock();
        self.process_expired_in_flight(&mut state);

        let mut map = HashMap::new();
        let all = attribute_names.is_empty() || attribute_names.iter().any(|a| a == "All");

        let now = Instant::now();
        let visible_count = state
            .messages
            .iter()
            .filter(|m| m.visible_at <= now)
            .count();
        let delayed_count = state.messages.iter().filter(|m| m.visible_at > now).count();
        let in_flight_count = state.in_flight.len();

        let check = |key: &str| all || attribute_names.iter().any(|a| a == key);

        if check("QueueArn") {
            map.insert("QueueArn".to_string(), state.arn.clone());
        }
        if check("ApproximateNumberOfMessages") {
            map.insert(
                "ApproximateNumberOfMessages".to_string(),
                visible_count.to_string(),
            );
        }
        if check("ApproximateNumberOfMessagesNotVisible") {
            map.insert(
                "ApproximateNumberOfMessagesNotVisible".to_string(),
                in_flight_count.to_string(),
            );
        }
        if check("ApproximateNumberOfMessagesDelayed") {
            map.insert(
                "ApproximateNumberOfMessagesDelayed".to_string(),
                delayed_count.to_string(),
            );
        }
        if check("VisibilityTimeout") {
            map.insert(
                "VisibilityTimeout".to_string(),
                state.attributes.visibility_timeout.to_string(),
            );
        }
        if check("DelaySeconds") {
            map.insert(
                "DelaySeconds".to_string(),
                state.attributes.delay_seconds.to_string(),
            );
        }
        if check("ReceiveMessageWaitTimeSeconds") {
            map.insert(
                "ReceiveMessageWaitTimeSeconds".to_string(),
                state.attributes.receive_wait_time_seconds.to_string(),
            );
        }
        if check("MaximumMessageSize") {
            map.insert(
                "MaximumMessageSize".to_string(),
                state.attributes.max_message_size.to_string(),
            );
        }
        if check("MessageRetentionPeriod") {
            map.insert(
                "MessageRetentionPeriod".to_string(),
                state.attributes.message_retention_period.to_string(),
            );
        }
        if check("CreatedTimestamp") {
            map.insert(
                "CreatedTimestamp".to_string(),
                state.attributes.created_timestamp.timestamp().to_string(),
            );
        }
        if check("LastModifiedTimestamp") {
            map.insert(
                "LastModifiedTimestamp".to_string(),
                state
                    .attributes
                    .last_modified_timestamp
                    .timestamp()
                    .to_string(),
            );
        }
        if check("FifoQueue") && state.attributes.is_fifo {
            map.insert("FifoQueue".to_string(), "true".to_string());
        }
        if check("ContentBasedDeduplication") && state.attributes.is_fifo {
            map.insert(
                "ContentBasedDeduplication".to_string(),
                state.attributes.content_based_deduplication.to_string(),
            );
        }
        if check("RedrivePolicy") {
            if let Some(ref r) = state.attributes.redrive_policy {
                map.insert("RedrivePolicy".to_string(), r.clone());
            }
        }

        Ok(map)
    }

    pub fn set_queue_attributes(
        &self,
        queue_id: &str,
        attributes: HashMap<String, String>,
    ) -> Result<(), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;

        let mut state = q.lock();
        state.attributes.last_modified_timestamp = Utc::now();

        for (k, v) in attributes {
            match k.as_str() {
                "VisibilityTimeout" => {
                    state.attributes.visibility_timeout = v.parse().unwrap_or(30);
                }
                "DelaySeconds" => {
                    state.attributes.delay_seconds = v.parse().unwrap_or(0);
                }
                "ReceiveMessageWaitTimeSeconds" => {
                    state.attributes.receive_wait_time_seconds = v.parse().unwrap_or(0);
                }
                "MaximumMessageSize" => {
                    state.attributes.max_message_size = v.parse().unwrap_or(262144);
                }
                "MessageRetentionPeriod" => {
                    state.attributes.message_retention_period = v.parse().unwrap_or(345600);
                }
                "ContentBasedDeduplication" => {
                    state.attributes.content_based_deduplication = v.eq_ignore_ascii_case("true");
                }
                "RedrivePolicy" => {
                    state.attributes.redrive_policy = Some(v);
                }
                _ => {}
            }
        }

        Ok(())
    }

    pub fn purge_queue(&self, queue_id: &str) -> Result<(), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;

        let mut state = q.lock();
        state.purge();
        Ok(())
    }

    pub fn send_message(
        &self,
        queue_id: &str,
        body: String,
        delay_seconds: Option<u32>,
        message_attributes: Option<HashMap<String, MessageAttributeValue>>,
        message_group_id: Option<String>,
        message_deduplication_id: Option<String>,
    ) -> Result<(String, String, Option<String>), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;

        let md5 = Self::calculate_md5(&body);
        let message_id = uuid::Uuid::new_v4().to_string();
        let mut state = q.lock();

        let effective_delay = delay_seconds.unwrap_or(state.attributes.delay_seconds);
        let visible_at = Instant::now() + Duration::from_secs(effective_delay as u64);

        let mut seq_str = None;
        if state.attributes.is_fifo {
            state.sequence_counter += 1;
            seq_str = Some(state.sequence_counter.to_string());

            let dedup_id = message_deduplication_id.clone().unwrap_or_else(|| {
                if state.attributes.content_based_deduplication {
                    md5.clone()
                } else {
                    message_id.clone()
                }
            });

            // Check 5-minute dedup window
            let now = Instant::now();
            state
                .dedup_cache
                .retain(|_, time| now.duration_since(*time) < Duration::from_secs(300));

            if state.dedup_cache.contains_key(&dedup_id) {
                // Deduplicated! Return existing message id
                return Ok((message_id, md5, seq_str));
            }

            state.dedup_cache.insert(dedup_id, now);
        }

        let mut attrs = HashMap::new();
        attrs.insert("ApproximateReceiveCount".to_string(), "0".to_string());
        attrs.insert(
            "SentTimestamp".to_string(),
            Utc::now().timestamp_millis().to_string(),
        );

        let msg = SqsMessage {
            message_id: message_id.clone(),
            receipt_handle: String::new(),
            md5_of_body: md5.clone(),
            body,
            attributes: attrs,
            message_attributes: message_attributes.unwrap_or_default(),
            receive_count: 0,
            sent_timestamp: Utc::now(),
            first_received_timestamp: None,
            visible_at,
            message_group_id,
            message_deduplication_id,
            sequence_number: seq_str.as_ref().and_then(|s| s.parse().ok()),
        };

        state.messages.push_back(msg);
        state.notify.notify_waiters();

        Ok((message_id, md5, seq_str))
    }

    pub fn send_message_batch(
        &self,
        queue_id: &str,
        entries: Vec<SendMessageBatchEntry>,
    ) -> Result<(Vec<SendMessageBatchResultEntry>, Vec<BatchErrorEntry>), RustStackError> {
        let mut successful = Vec::new();
        let errors = Vec::new();

        for entry in entries {
            let attrs_md5 = entry.message_attributes.as_ref().and_then(|attrs| {
                (!attrs.is_empty()).then(|| Self::calculate_message_attributes_md5(attrs))
            });
            if let Ok((msg_id, md5, seq)) = self.send_message(
                queue_id,
                entry.message_body,
                entry.delay_seconds,
                entry.message_attributes,
                entry.message_group_id,
                entry.message_deduplication_id,
            ) {
                successful.push(SendMessageBatchResultEntry {
                    id: entry.id,
                    message_id: msg_id,
                    md5_of_message_body: md5,
                    md5_of_message_attributes: attrs_md5,
                    sequence_number: seq,
                });
            }
        }

        Ok((successful, errors))
    }

    pub async fn receive_message(
        &self,
        queue_id: &str,
        max_number_of_messages: u32,
        visibility_timeout_opt: Option<u32>,
        wait_time_seconds_opt: Option<u32>,
    ) -> Result<Vec<SqsMessage>, RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;

        let (notify, wait_time) = {
            let state = q.lock();
            let wait = wait_time_seconds_opt.unwrap_or(state.attributes.receive_wait_time_seconds);
            (state.notify.clone(), Duration::from_secs(wait as u64))
        };

        let max_msgs = max_number_of_messages.clamp(1, 10) as usize;
        let start = Instant::now();
        let deadline = start + wait_time;

        loop {
            // Delayed messages become visible mid-poll (e.g. queue-level
            // DelaySeconds + a long-poll ReceiveMessage): wake at the
            // earliest such message, not only on new sends.
            let next_visible: Option<Instant> = {
                let mut state = q.lock();
                self.process_expired_in_flight(&mut state);

                let now = Instant::now();
                let vt = visibility_timeout_opt.unwrap_or(state.attributes.visibility_timeout);
                let mut result = Vec::new();

                let mut i = 0;
                while i < state.messages.len() && result.len() < max_msgs {
                    if state.messages[i].visible_at <= now {
                        let mut msg = state.messages.remove(i).unwrap();
                        let handle = uuid::Uuid::new_v4().to_string();
                        msg.receipt_handle = handle.clone();
                        msg.receive_count += 1;
                        if msg.first_received_timestamp.is_none() {
                            msg.first_received_timestamp = Some(Utc::now());
                        }
                        msg.visible_at = Instant::now() + Duration::from_secs(vt as u64);

                        msg.attributes.insert(
                            "ApproximateReceiveCount".to_string(),
                            msg.receive_count.to_string(),
                        );
                        msg.attributes.insert(
                            "ApproximateFirstReceiveTimestamp".to_string(),
                            msg.first_received_timestamp
                                .unwrap()
                                .timestamp_millis()
                                .to_string(),
                        );

                        state.in_flight.insert(handle, msg.clone());
                        result.push(msg);
                    } else {
                        i += 1;
                    }
                }

                if !result.is_empty() {
                    return Ok(result);
                }

                state
                    .messages
                    .iter()
                    .filter(|m| m.visible_at > now)
                    .map(|m| m.visible_at)
                    .min()
            };

            if wait_time.is_zero() || Instant::now() >= deadline {
                break;
            }

            let wake_at = next_visible.unwrap_or(deadline).min(deadline);
            let sleep_for = wake_at.saturating_duration_since(Instant::now());
            if sleep_for.is_zero() {
                continue;
            }

            tokio::select! {
                _ = notify.notified() => {},
                _ = tokio::time::sleep(sleep_for) => {},
            }
        }

        Ok(Vec::new())
    }

    pub fn delete_message(
        &self,
        queue_id: &str,
        receipt_handle: &str,
    ) -> Result<(), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;

        let mut state = q.lock();
        state.in_flight.remove(receipt_handle);
        Ok(())
    }

    pub fn delete_message_batch(
        &self,
        queue_id: &str,
        entries: Vec<DeleteMessageBatchEntry>,
    ) -> Result<(Vec<String>, Vec<BatchErrorEntry>), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;

        let mut state = q.lock();
        let mut successful = Vec::new();
        let errors = Vec::new();

        for entry in entries {
            state.in_flight.remove(&entry.receipt_handle);
            successful.push(entry.id);
        }

        Ok((successful, errors))
    }

    pub fn change_message_visibility(
        &self,
        queue_id: &str,
        receipt_handle: &str,
        visibility_timeout: u32,
    ) -> Result<(), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;

        let mut state = q.lock();
        if let Some(msg) = state.in_flight.get_mut(receipt_handle) {
            msg.visible_at = Instant::now() + Duration::from_secs(visibility_timeout as u64);
        }

        Ok(())
    }

    pub fn change_message_visibility_batch(
        &self,
        queue_id: &str,
        entries: Vec<ChangeMessageVisibilityBatchEntry>,
    ) -> Result<(Vec<String>, Vec<BatchErrorEntry>), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;

        let mut state = q.lock();
        let mut successful = Vec::new();
        let errors = Vec::new();

        for entry in entries {
            if let Some(msg) = state.in_flight.get_mut(&entry.receipt_handle) {
                msg.visible_at =
                    Instant::now() + Duration::from_secs(entry.visibility_timeout as u64);
            }
            successful.push(entry.id);
        }

        Ok((successful, errors))
    }

    pub fn tag_queue(
        &self,
        queue_id: &str,
        tags: HashMap<String, String>,
    ) -> Result<(), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;
        let mut state = q.lock();
        for (k, v) in tags {
            state.tags.insert(k, v);
        }
        Ok(())
    }

    pub fn untag_queue(&self, queue_id: &str, tag_keys: &[String]) -> Result<(), RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;
        let mut state = q.lock();
        for k in tag_keys {
            state.tags.remove(k);
        }
        Ok(())
    }

    pub fn list_queue_tags(
        &self,
        queue_id: &str,
    ) -> Result<HashMap<String, String>, RustStackError> {
        let name = self.resolve_queue_name(queue_id);
        let q = self.queues.get(&name).ok_or_else(|| {
            RustStackError::sqs_not_found(
                "AWS.SimpleQueueService.NonExistentQueue",
                "The specified queue does not exist.",
            )
        })?;
        let state = q.lock();
        Ok(state.tags.clone())
    }

    pub fn reset(&self) {
        self.queues.clear();
    }

    pub fn dump_state(&self) -> SqsSnapshot {
        let mut qs = Vec::new();
        for entry in self.queues.iter() {
            let queue = entry.value();
            let state = queue.lock();
            let mut msgs: Vec<SqsMessageSnapshot> = state
                .messages
                .iter()
                .map(SqsMessageSnapshot::from)
                .collect();
            for m in state.in_flight.values() {
                msgs.push(m.into());
            }
            qs.push(QueueSnapshot {
                url: state.url.clone(),
                name: state.name.clone(),
                arn: state.arn.clone(),
                attributes: state.attributes.clone(),
                messages: msgs,
                tags: state.tags.clone(),
            });
        }
        SqsSnapshot { queues: qs }
    }

    pub fn load_state(&self, snapshot: SqsSnapshot) {
        self.queues.clear();
        for q_snap in snapshot.queues {
            let state = QueueState {
                name: q_snap.name.clone(),
                url: q_snap.url.clone(),
                arn: q_snap.arn.clone(),
                attributes: q_snap.attributes,
                messages: q_snap.messages.into_iter().map(Into::into).collect(),
                in_flight: HashMap::new(),
                dedup_cache: HashMap::new(),
                sequence_counter: 0,
                notify: Arc::new(Notify::new()),
                tags: q_snap.tags,
            };
            self.queues
                .insert(q_snap.name.clone(), Arc::new(Mutex::new(state)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_queue_name_accepts_aws_queue_url_shapes() {
        let engine = SqsEngine::new("000000000000".to_string(), "us-east-1".to_string());
        assert_eq!(
            engine.resolve_queue_name(
                "https://sqs.us-west-2.amazonaws.com/123456789012/example-orders-queue"
            ),
            "example-orders-queue"
        );
        assert_eq!(
            engine.resolve_queue_name("http://localhost:4566/000000000000/example-orders-queue"),
            "example-orders-queue"
        );
        assert_eq!(
            engine.resolve_queue_name("arn:aws:sqs:us-east-1:000000000000:example-orders-queue"),
            "example-orders-queue"
        );
    }

    #[test]
    fn message_attributes_md5_matches_the_aws_canonical_digest() {
        // Reference digests computed with an independent implementation of
        // the AWS algorithm: attributes sorted by name; per attribute
        // 4-byte big-endian length + name, then length + DataType, then
        // transport byte (0x01 String / 0x02 Binary) + length + value.
        let mut attrs = HashMap::new();
        attrs.insert(
            "traceId".to_string(),
            MessageAttributeValue {
                data_type: "String".to_string(),
                string_value: Some("11111111-2222-3333-4444-555555555555".to_string()),
                binary_value: None,
            },
        );
        assert_eq!(
            SqsEngine::calculate_message_attributes_md5(&attrs),
            "eb46854758ae9fa2188a8b4300fecb6a"
        );

        // Sorted-name order matters: {a,b} vs {b,a} must digest the same.
        let mut attrs = HashMap::new();
        attrs.insert(
            "b".to_string(),
            MessageAttributeValue {
                data_type: "String".to_string(),
                string_value: Some("two".to_string()),
                binary_value: None,
            },
        );
        attrs.insert(
            "a".to_string(),
            MessageAttributeValue {
                data_type: "String".to_string(),
                string_value: Some("one".to_string()),
                binary_value: None,
            },
        );
        assert_eq!(
            SqsEngine::calculate_message_attributes_md5(&attrs),
            "dbe5cf7779eae4bb2d740e3abd1670b1"
        );
    }
}
