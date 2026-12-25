use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, Response, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{any, delete, get};
use axum::Router;
use clap::Parser;
use http_body_util::BodyExt;
use ruststack_core::{AwsService, ChaosDecision, ChaosEngine, Dispatcher};
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

#[cfg(feature = "acm")]
use ruststack_acm::{handle_acm_request, AcmState};
#[cfg(feature = "apigateway")]
use ruststack_apigateway::{handle_apigateway_request, ApiGatewayState};
#[cfg(feature = "appsync")]
use ruststack_appsync::{handle_appsync_request, AppSyncState};
#[cfg(feature = "athena")]
use ruststack_athena::{handle_athena_request, AthenaState};
#[cfg(feature = "bedrock")]
use ruststack_bedrock::{handle_bedrock_request, BedrockState};
#[cfg(feature = "cloudformation")]
use ruststack_cloudformation::{handle_cloudformation_request, CloudFormationState};
#[cfg(feature = "cloudwatch")]
use ruststack_cloudwatch::{handle_cloudwatch_request, CloudWatchState};
#[cfg(feature = "cognito")]
use ruststack_cognito::{handle_cognito_request, CognitoState};
#[cfg(feature = "dynamodb")]
use ruststack_dynamodb::{handle_dynamodb_request, DynamoDbEngine};
#[cfg(feature = "ec2")]
use ruststack_ec2::{handle_ec2_request, Ec2State};
#[cfg(feature = "ecr")]
use ruststack_ecr::{handle_ecr_request, EcrState};
#[cfg(feature = "ecs")]
use ruststack_ecs::{handle_ecs_request, EcsState};
#[cfg(feature = "elasticache")]
use ruststack_elasticache::{handle_elasticache_request, ElastiCacheState};
#[cfg(feature = "elbv2")]
use ruststack_elbv2::{handle_elbv2_request, Elbv2State};
#[cfg(feature = "events")]
use ruststack_eventbridge::{handle_eventbridge_request, EventBridgeEngine};
#[cfg(feature = "iam")]
use ruststack_iam::{handle_iam_request, IamState};
#[cfg(feature = "kinesis")]
use ruststack_kinesis::{handle_kinesis_request, KinesisState};
#[cfg(feature = "kms")]
use ruststack_kms::{handle_kms_request, KmsState};
#[cfg(feature = "lambda")]
use ruststack_lambda::{handle_lambda_request, LambdaState};
#[cfg(feature = "logs")]
use ruststack_logs::{handle_logs_request, LogsState};
#[cfg(feature = "msk")]
use ruststack_msk::{handle_msk_request, MskState};
#[cfg(feature = "opensearch")]
use ruststack_opensearch::{handle_opensearch_request, OpenSearchState};
#[cfg(feature = "organizations")]
use ruststack_organizations::{handle_organizations_request, OrganizationsState};
#[cfg(feature = "pipes")]
use ruststack_pipes::{handle_pipes_request, PipesState};
#[cfg(feature = "rds")]
use ruststack_rds::{handle_rds_request, RdsState};
#[cfg(feature = "redshift")]
use ruststack_redshift::{handle_redshift_request, RedshiftState};
#[cfg(feature = "route53")]
use ruststack_route53::{handle_route53_request, Route53State};
#[cfg(all(
    feature = "s3",
    any(feature = "sqs", feature = "sns", feature = "events")
))]
use ruststack_s3::S3NotificationTarget;
#[cfg(feature = "s3")]
use ruststack_s3::{handle_s3_request, InMemoryStorage, S3Storage};
#[cfg(feature = "secretsmanager")]
use ruststack_secretsmanager::{handle_secretsmanager_request, SecretsManagerEngine};
#[cfg(feature = "ses")]
use ruststack_ses::{handle_ses_request, SesState};
#[cfg(feature = "sns")]
use ruststack_sns::{handle_sns_request, SnsEngine};
#[cfg(feature = "sqs")]
use ruststack_sqs::{handle_sqs_request, SqsEngine};
#[cfg(feature = "ssm")]
use ruststack_ssm::{handle_ssm_request, SsmEngine};
#[cfg(feature = "stepfunctions")]
use ruststack_stepfunctions::{handle_stepfunctions_request, StepFunctionsState};
#[cfg(feature = "sts")]
use ruststack_sts::{handle_sts_request, StsEngine};
#[cfg(feature = "wafv2")]
use ruststack_wafv2::{handle_wafv2_request, Wafv2State};

use crate::chaos_api::{
    add_chaos_rule_handler, clear_chaos_rules_handler, delete_chaos_rule_handler,
    disable_chaos_handler, enable_chaos_handler, list_chaos_rules_handler,
};
use crate::state_api::{state_dump_handler, state_load_handler, state_reset_handler};
use crate::ui::serve_ui;

/// Returns the list of AWS service names compiled into this binary.
#[optimize(size)]
#[allow(clippy::vec_init_then_push)]
pub fn enabled_services() -> Vec<&'static str> {
    #[allow(unused_mut)]
    let mut services = Vec::new();
    #[cfg(feature = "s3")]
    services.push("s3");
    #[cfg(feature = "sqs")]
    services.push("sqs");
    #[cfg(feature = "sns")]
    services.push("sns");
    #[cfg(feature = "events")]
    services.push("events");
    #[cfg(feature = "ssm")]
    services.push("ssm");
    #[cfg(feature = "secretsmanager")]
    services.push("secretsmanager");
    #[cfg(feature = "sts")]
    services.push("sts");
    #[cfg(feature = "dynamodb")]
    {
        services.push("dynamodb");
        services.push("dynamodbstreams");
    }
    #[cfg(feature = "kms")]
    services.push("kms");
    #[cfg(feature = "logs")]
    services.push("logs");
    #[cfg(feature = "iam")]
    services.push("iam");
    #[cfg(feature = "cloudwatch")]
    services.push("cloudwatch");
    #[cfg(feature = "ses")]
    services.push("ses");
    #[cfg(feature = "kinesis")]
    services.push("kinesis");
    #[cfg(feature = "lambda")]
    services.push("lambda");
    #[cfg(feature = "cognito")]
    services.push("cognito");
    #[cfg(feature = "apigateway")]
    services.push("apigateway");
    #[cfg(feature = "route53")]
    services.push("route53");
    #[cfg(feature = "stepfunctions")]
    services.push("stepfunctions");
    #[cfg(feature = "cloudformation")]
    services.push("cloudformation");
    #[cfg(feature = "ecr")]
    services.push("ecr");
    #[cfg(feature = "ecs")]
    services.push("ecs");
    #[cfg(feature = "ec2")]
    services.push("ec2");
    #[cfg(feature = "elbv2")]
    services.push("elbv2");
    #[cfg(feature = "bedrock")]
    services.push("bedrock");
    #[cfg(feature = "opensearch")]
    services.push("opensearch");
    #[cfg(feature = "athena")]
    services.push("athena");
    #[cfg(feature = "rds")]
    services.push("rds");
    #[cfg(feature = "elasticache")]
    services.push("elasticache");
    #[cfg(feature = "redshift")]
    services.push("redshift");
    #[cfg(feature = "acm")]
    services.push("acm");
    #[cfg(feature = "wafv2")]
    services.push("wafv2");
    #[cfg(feature = "organizations")]
    services.push("organizations");
    #[cfg(feature = "pipes")]
    services.push("pipes");
    #[cfg(feature = "msk")]
    services.push("msk");
    #[cfg(feature = "appsync")]
    services.push("appsync");
    services
}

#[optimize(size)]
fn default_services_csv() -> String {
    enabled_services().join(",")
}

#[derive(Parser, Debug, Clone)]
#[command(
    name = "ruststack",
    about = "Blazing-fast local AWS cloud emulator in Rust"
)]
pub struct Opts {
    #[arg(short, long, default_value = "4566", env = "PORT")]
    pub port: u16,

    #[arg(long, default_value = "0.0.0.0", env = "HOST")]
    pub host: String,

    #[arg(short, long, default_value_t = default_services_csv(), env = "SERVICES")]
    pub services: String,

    #[arg(long, default_value = "us-east-1", env = "DEFAULT_REGION")]
    pub region: String,

    #[arg(long, default_value = "000000000000", env = "ACCOUNT_ID")]
    pub account_id: String,

    #[arg(long, env = "RUSTSTACK_DATA_DIR", alias = "data-dir")]
    pub data_dir: Option<String>,

    #[arg(long, env = "PERSISTENCE", default_value_t = false)]
    pub persistence: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            port: 4566,
            host: "0.0.0.0".to_string(),
            services: default_services_csv(),
            region: "us-east-1".to_string(),
            account_id: "000000000000".to_string(),
            data_dir: None,
            persistence: false,
        }
    }
}

#[cfg(all(
    feature = "s3",
    any(feature = "sqs", feature = "sns", feature = "events")
))]
pub struct ServerNotificationTarget {
    #[cfg(feature = "sqs")]
    sqs: Arc<SqsEngine>,
    #[cfg(feature = "sns")]
    sns: Arc<SnsEngine>,
    #[cfg(feature = "events")]
    eventbridge: Arc<EventBridgeEngine>,
}

#[cfg(all(
    feature = "s3",
    any(feature = "sqs", feature = "sns", feature = "events")
))]
impl ServerNotificationTarget {
    pub fn new(
        #[cfg(feature = "sqs")] sqs: Arc<SqsEngine>,
        #[cfg(feature = "sns")] sns: Arc<SnsEngine>,
        #[cfg(feature = "events")] eventbridge: Arc<EventBridgeEngine>,
    ) -> Self {
        Self {
            #[cfg(feature = "sqs")]
            sqs,
            #[cfg(feature = "sns")]
            sns,
            #[cfg(feature = "events")]
            eventbridge,
        }
    }
}

#[cfg(all(
    feature = "s3",
    any(feature = "sqs", feature = "sns", feature = "events")
))]
impl S3NotificationTarget for ServerNotificationTarget {
    fn send_sqs(&self, queue_arn: &str, payload: &str) {
        #[cfg(feature = "sqs")]
        {
            let _ = self
                .sqs
                .send_message(queue_arn, payload.to_string(), None, None, None, None);
        }
        #[cfg(not(feature = "sqs"))]
        let _ = (queue_arn, payload);
    }

    fn send_sns(&self, topic_arn: &str, payload: &str) {
        #[cfg(feature = "sns")]
        {
            let _ = self
                .sns
                .publish(topic_arn, payload.to_string(), None, None, None, None);
        }
        #[cfg(not(feature = "sns"))]
        let _ = (topic_arn, payload);
    }

    fn send_eventbridge(&self, source: &str, detail_type: &str, detail: &str) {
        #[cfg(feature = "events")]
        {
            let _ = self.eventbridge.put_events(vec![
                ruststack_eventbridge::types::PutEventsRequestEntry {
                    event_bus_name: Some("default".to_string()),
                    source: Some(source.to_string()),
                    detail_type: Some(detail_type.to_string()),
                    detail: Some(detail.to_string()),
                    resources: None,
                    time: None,
                    trace_header: None,
                },
            ]);
        }
        #[cfg(not(feature = "events"))]
        let _ = (source, detail_type, detail);
    }
}

#[derive(Clone)]
pub struct AppState {
    #[cfg(feature = "s3")]
    pub s3_storage: Arc<dyn S3Storage>,
    #[cfg(feature = "sqs")]
    pub sqs_engine: Arc<SqsEngine>,
    #[cfg(feature = "sns")]
    pub sns_engine: Arc<SnsEngine>,
    #[cfg(feature = "events")]
    pub eventbridge_engine: Arc<EventBridgeEngine>,
    #[cfg(feature = "ssm")]
    pub ssm_engine: Arc<SsmEngine>,
    #[cfg(feature = "secretsmanager")]
    pub secretsmanager_engine: Arc<SecretsManagerEngine>,
    #[cfg(feature = "sts")]
    pub sts_engine: Arc<StsEngine>,
    #[cfg(feature = "dynamodb")]
    pub dynamodb_engine: Arc<DynamoDbEngine>,
    #[cfg(feature = "kms")]
    pub kms_state: Arc<KmsState>,
    #[cfg(feature = "logs")]
    pub logs_state: Arc<LogsState>,
    #[cfg(feature = "iam")]
    pub iam_state: Arc<IamState>,
    #[cfg(feature = "cloudwatch")]
    pub cloudwatch_state: Arc<CloudWatchState>,
    #[cfg(feature = "ses")]
    pub ses_state: Arc<SesState>,
    #[cfg(feature = "kinesis")]
    pub kinesis_state: Arc<KinesisState>,
    #[cfg(feature = "lambda")]
    pub lambda_state: Arc<LambdaState>,
    #[cfg(feature = "cognito")]
    pub cognito_state: Arc<CognitoState>,
    #[cfg(feature = "apigateway")]
    pub apigateway_state: Arc<ApiGatewayState>,
    #[cfg(feature = "route53")]
    pub route53_state: Arc<Route53State>,
    #[cfg(feature = "stepfunctions")]
    pub stepfunctions_state: Arc<StepFunctionsState>,
    #[cfg(feature = "cloudformation")]
    pub cloudformation_state: Arc<CloudFormationState>,
    #[cfg(feature = "ecr")]
    pub ecr_state: Arc<EcrState>,
    #[cfg(feature = "ecs")]
    pub ecs_state: Arc<EcsState>,
    #[cfg(feature = "ec2")]
    pub ec2_state: Arc<Ec2State>,
    #[cfg(feature = "elbv2")]
    pub elbv2_state: Arc<Elbv2State>,
    #[cfg(feature = "bedrock")]
    pub bedrock_state: Arc<BedrockState>,
    #[cfg(feature = "opensearch")]
    pub opensearch_state: Arc<OpenSearchState>,
    #[cfg(feature = "athena")]
    pub athena_state: Arc<AthenaState>,
    #[cfg(feature = "rds")]
    pub rds_state: Arc<RdsState>,
    #[cfg(feature = "elasticache")]
    pub elasticache_state: Arc<ElastiCacheState>,
    #[cfg(feature = "redshift")]
    pub redshift_state: Arc<RedshiftState>,
    #[cfg(feature = "acm")]
    pub acm_state: Arc<AcmState>,
    #[cfg(feature = "wafv2")]
    pub wafv2_state: Arc<Wafv2State>,
    #[cfg(feature = "organizations")]
    pub organizations_state: Arc<OrganizationsState>,
    #[cfg(feature = "pipes")]
    pub pipes_state: Arc<PipesState>,
    #[cfg(feature = "msk")]
    pub msk_state: Arc<MskState>,
    #[cfg(feature = "appsync")]
    pub appsync_state: Arc<AppSyncState>,
    pub chaos_engine: Arc<ChaosEngine>,
    pub region: String,
    pub account_id: String,
}

impl AppState {
    /// Initializes all AWS service engines enabled at compile time.
    pub fn new(region: String, account_id: String) -> Self {
        #[cfg(feature = "s3")]
        let s3_storage: Arc<dyn S3Storage> = Arc::new(InMemoryStorage::new());
        #[cfg(feature = "sqs")]
        let sqs_engine = Arc::new(SqsEngine::new(account_id.clone(), region.clone()));
        #[cfg(feature = "sns")]
        let sns_engine = Arc::new(SnsEngine::new(
            sqs_engine.clone(),
            account_id.clone(),
            region.clone(),
        ));
        #[cfg(feature = "events")]
        let eventbridge_engine = Arc::new(EventBridgeEngine::new(
            sqs_engine.clone(),
            sns_engine.clone(),
            account_id.clone(),
            region.clone(),
        ));

        Self {
            #[cfg(feature = "s3")]
            s3_storage,
            #[cfg(feature = "sqs")]
            sqs_engine,
            #[cfg(feature = "sns")]
            sns_engine,
            #[cfg(feature = "events")]
            eventbridge_engine,
            #[cfg(feature = "ssm")]
            ssm_engine: Arc::new(SsmEngine::new(account_id.clone(), region.clone())),
            #[cfg(feature = "secretsmanager")]
            secretsmanager_engine: Arc::new(SecretsManagerEngine::new(
                account_id.clone(),
                region.clone(),
            )),
            #[cfg(feature = "sts")]
            sts_engine: Arc::new(StsEngine::new(account_id.clone(), region.clone())),
            #[cfg(feature = "dynamodb")]
            dynamodb_engine: Arc::new(DynamoDbEngine::new(account_id.clone(), region.clone())),
            #[cfg(feature = "kms")]
            kms_state: Arc::new(KmsState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "logs")]
            logs_state: Arc::new(LogsState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "iam")]
            iam_state: Arc::new(IamState::new(account_id.clone())),
            #[cfg(feature = "cloudwatch")]
            cloudwatch_state: Arc::new(CloudWatchState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "ses")]
            ses_state: Arc::new(SesState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "kinesis")]
            kinesis_state: Arc::new(KinesisState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "lambda")]
            lambda_state: Arc::new(LambdaState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "cognito")]
            cognito_state: Arc::new(CognitoState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "apigateway")]
            apigateway_state: Arc::new(ApiGatewayState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "route53")]
            route53_state: Arc::new(Route53State::new(account_id.clone(), region.clone())),
            #[cfg(feature = "stepfunctions")]
            stepfunctions_state: Arc::new(StepFunctionsState::new(
                account_id.clone(),
                region.clone(),
            )),
            #[cfg(feature = "cloudformation")]
            cloudformation_state: Arc::new(CloudFormationState::new(
                account_id.clone(),
                region.clone(),
            )),
            #[cfg(feature = "ecr")]
            ecr_state: Arc::new(EcrState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "ecs")]
            ecs_state: Arc::new(EcsState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "ec2")]
            ec2_state: Arc::new(Ec2State::new(account_id.clone(), region.clone())),
            #[cfg(feature = "elbv2")]
            elbv2_state: Arc::new(Elbv2State::new(account_id.clone(), region.clone())),
            #[cfg(feature = "bedrock")]
            bedrock_state: Arc::new(BedrockState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "opensearch")]
            opensearch_state: Arc::new(OpenSearchState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "athena")]
            athena_state: Arc::new(AthenaState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "rds")]
            rds_state: Arc::new(RdsState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "elasticache")]
            elasticache_state: Arc::new(ElastiCacheState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "redshift")]
            redshift_state: Arc::new(RedshiftState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "acm")]
            acm_state: Arc::new(AcmState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "wafv2")]
            wafv2_state: Arc::new(Wafv2State::new(account_id.clone(), region.clone())),
            #[cfg(feature = "organizations")]
            organizations_state: Arc::new(OrganizationsState::new(
                account_id.clone(),
                region.clone(),
            )),
            #[cfg(feature = "pipes")]
            pipes_state: Arc::new(PipesState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "msk")]
            msk_state: Arc::new(MskState::new(account_id.clone(), region.clone())),
            #[cfg(feature = "appsync")]
            appsync_state: Arc::new(AppSyncState::new(account_id.clone(), region.clone())),
            chaos_engine: Arc::new(ChaosEngine::new()),
            region,
            account_id,
        }
    }
}

pub fn create_router(state: AppState) -> Router {
    #[cfg(all(
        feature = "s3",
        any(feature = "sqs", feature = "sns", feature = "events")
    ))]
    state
        .s3_storage
        .set_notification_target(Arc::new(ServerNotificationTarget::new(
            #[cfg(feature = "sqs")]
            state.sqs_engine.clone(),
            #[cfg(feature = "sns")]
            state.sns_engine.clone(),
            #[cfg(feature = "events")]
            state.eventbridge_engine.clone(),
        )));

    #[cfg(all(feature = "lambda", feature = "sqs"))]
    state.lambda_state.set_sqs_engine(state.sqs_engine.clone());

    #[cfg(all(feature = "cloudwatch", feature = "sns"))]
    state
        .cloudwatch_state
        .set_sns_engine(state.sns_engine.clone());

    #[cfg(all(feature = "apigateway", feature = "lambda"))]
    state
        .apigateway_state
        .set_lambda_state(state.lambda_state.clone());

    #[cfg(all(feature = "stepfunctions", feature = "lambda"))]
    state
        .stepfunctions_state
        .set_lambda_state(state.lambda_state.clone());

    #[cfg(all(
        feature = "cloudformation",
        feature = "s3",
        feature = "sqs",
        feature = "sns",
        feature = "dynamodb",
        feature = "iam"
    ))]
    state.cloudformation_state.set_services(
        Some(state.s3_storage.clone()),
        Some(state.sqs_engine.clone()),
        Some(state.sns_engine.clone()),
        Some(state.dynamodb_engine.clone()),
        Some(state.iam_state.clone()),
    );

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any)
        .expose_headers(Any);

    Router::new()
        .route("/_ruststack/ui", get(serve_ui))
        .route("/_ruststack/ui/", get(serve_ui))
        .route("/_ruststack/health", get(health_check))
        .route("/_ruststack/info", get(info_handler))
        .route("/_ruststack/state/reset", any(state_reset_handler))
        .route("/_ruststack/state/dump", any(state_dump_handler))
        .route("/_ruststack/state/load", any(state_load_handler))
        .route(
            "/_ruststack/chaos/rules",
            get(list_chaos_rules_handler)
                .post(add_chaos_rule_handler)
                .delete(clear_chaos_rules_handler),
        )
        .route(
            "/_ruststack/chaos/rules/{id}",
            delete(delete_chaos_rule_handler),
        )
        .route("/_ruststack/chaos/reset", any(clear_chaos_rules_handler))
        .route("/_ruststack/chaos/enable", any(enable_chaos_handler))
        .route("/_ruststack/chaos/disable", any(disable_chaos_handler))
        .route("/health", get(health_check))
        .fallback(any(gateway_handler))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health_check() -> impl IntoResponse {
    (
        StatusCode::OK,
        "{\"status\": \"running\", \"engine\": \"ruststack\"}",
    )
}

#[optimize(size)]
async fn info_handler(State(state): State<AppState>) -> impl IntoResponse {
    let mut features = serde_json::Map::new();
    #[cfg(feature = "s3")]
    features.insert(
        "s3".into(),
        serde_json::json!([
            "buckets",
            "objects",
            "multipart",
            "byte-range",
            "virtual-hosting",
            "bucket-notifications",
            "versioning",
            "lifecycle",
            "cors",
            "policy",
            "tagging"
        ]),
    );
    #[cfg(feature = "sqs")]
    features.insert(
        "sqs".into(),
        serde_json::json!([
            "standard-queue",
            "fifo-queue",
            "dlq-redrive",
            "long-polling",
            "batching",
            "visibility-timeout",
            "query-and-json-protocols",
            "tagging",
            "delays"
        ]),
    );
    #[cfg(feature = "sns")]
    features.insert(
        "sns".into(),
        serde_json::json!([
            "topics",
            "subscriptions",
            "sqs-fanout",
            "filter-policy",
            "raw-message-delivery",
            "http-webhooks",
            "query-and-json-protocols"
        ]),
    );
    #[cfg(feature = "events")]
    features.insert(
        "events".into(),
        serde_json::json!([
            "event-buses",
            "rules",
            "pattern-matching",
            "targets-sqs-sns",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "ssm")]
    features.insert(
        "ssm".into(),
        serde_json::json!([
            "parameters",
            "hierarchical-paths",
            "versioning",
            "secure-string",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "secretsmanager")]
    features.insert(
        "secretsmanager".into(),
        serde_json::json!([
            "secrets",
            "version-stages",
            "rotation",
            "binary-and-string",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "sts")]
    features.insert(
        "sts".into(),
        serde_json::json!([
            "caller-identity",
            "assume-role",
            "session-tokens",
            "query-and-json-protocols"
        ]),
    );
    #[cfg(feature = "dynamodb")]
    {
        features.insert(
            "dynamodb".into(),
            serde_json::json!([
                "tables",
                "crud",
                "query",
                "scan",
                "key-conditions",
                "filter-expressions",
                "gsi-lsi",
                "batching",
                "transactions",
                "ttl",
                "json-protocol"
            ]),
        );
        features.insert(
            "dynamodbstreams".into(),
            serde_json::json!([
                "shards",
                "shard-iterators",
                "get-records",
                "insert-modify-remove-capture"
            ]),
        );
    }
    #[cfg(feature = "kms")]
    features.insert(
        "kms".into(),
        serde_json::json!([
            "keys",
            "aliases",
            "encrypt-decrypt",
            "generate-data-key",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "logs")]
    features.insert(
        "logs".into(),
        serde_json::json!([
            "log-groups",
            "log-streams",
            "put-events",
            "filter-events",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "iam")]
    features.insert(
        "iam".into(),
        serde_json::json!([
            "roles",
            "policies",
            "users",
            "access-keys",
            "query-and-json-protocols"
        ]),
    );
    #[cfg(feature = "cloudwatch")]
    features.insert(
        "cloudwatch".into(),
        serde_json::json!([
            "put-metric-data",
            "get-metric-data",
            "get-metric-statistics",
            "alarms",
            "alarm-actions",
            "query-and-json-protocols"
        ]),
    );
    #[cfg(feature = "ses")]
    features.insert(
        "ses".into(),
        serde_json::json!([
            "send-email",
            "send-raw-email",
            "verify-identities",
            "templates",
            "send-templated-email",
            "quota",
            "query-and-json-protocols"
        ]),
    );
    #[cfg(feature = "kinesis")]
    features.insert(
        "kinesis".into(),
        serde_json::json!([
            "streams",
            "shards",
            "put-record",
            "put-records",
            "shard-iterators",
            "get-records",
            "resharding",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "lambda")]
    features.insert(
        "lambda".into(),
        serde_json::json!([
            "functions",
            "synchronous-invoke",
            "asynchronous-invoke",
            "event-source-mappings",
            "sqs-poller",
            "rest-and-json-protocols"
        ]),
    );
    #[cfg(feature = "cognito")]
    features.insert(
        "cognito".into(),
        serde_json::json!([
            "user-pools",
            "user-pool-clients",
            "sign-up",
            "admin-create-user",
            "auth",
            "jwt-tokens",
            "jwks",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "apigateway")]
    features.insert(
        "apigateway".into(),
        serde_json::json!([
            "rest-apis",
            "resources",
            "methods",
            "mock-integrations",
            "lambda-integrations",
            "deployments",
            "stages",
            "invocation-routing"
        ]),
    );
    #[cfg(feature = "route53")]
    features.insert(
        "route53".into(),
        serde_json::json!([
            "hosted-zones",
            "change-resource-record-sets",
            "list-resource-record-sets",
            "xml-and-json-protocols"
        ]),
    );
    #[cfg(feature = "stepfunctions")]
    features.insert(
        "stepfunctions".into(),
        serde_json::json!([
            "state-machines",
            "asl-execution-engine",
            "pass-task-choice-wait-succeed-fail",
            "execution-history",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "cloudformation")]
    features.insert(
        "cloudformation".into(),
        serde_json::json!([
            "stack-lifecycle",
            "template-parser",
            "resource-orchestration",
            "outputs",
            "xml-and-json-protocols"
        ]),
    );
    #[cfg(feature = "ecr")]
    features.insert(
        "ecr".into(),
        serde_json::json!([
            "repositories",
            "image-manifests",
            "tags",
            "digests",
            "auth-tokens",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "ecs")]
    features.insert(
        "ecs".into(),
        serde_json::json!([
            "clusters",
            "task-definitions",
            "tasks",
            "services",
            "fargate-launch-type",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "ec2")]
    features.insert(
        "ec2".into(),
        serde_json::json!([
            "vpcs",
            "subnets",
            "security-groups",
            "ingress-rules",
            "key-pairs",
            "instances",
            "xml-and-query-protocols"
        ]),
    );
    #[cfg(feature = "elbv2")]
    features.insert(
        "elbv2".into(),
        serde_json::json!([
            "application-load-balancers",
            "target-groups",
            "target-registration",
            "listeners",
            "health-checks",
            "xml-and-query-protocols"
        ]),
    );
    #[cfg(feature = "bedrock")]
    features.insert(
        "bedrock".into(),
        serde_json::json!([
            "foundation-models",
            "claude-llama-titan-models",
            "model-invocation",
            "streaming-token-responses",
            "rest-and-json-protocols"
        ]),
    );
    #[cfg(feature = "opensearch")]
    features.insert(
        "opensearch".into(),
        serde_json::json!([
            "domains",
            "cluster-configurations",
            "search-endpoints",
            "encryption",
            "rest-and-json-protocols"
        ]),
    );
    #[cfg(feature = "athena")]
    features.insert(
        "athena".into(),
        serde_json::json!([
            "query-execution",
            "named-queries",
            "workgroups",
            "result-sets",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "rds")]
    features.insert(
        "rds".into(),
        serde_json::json!([
            "db-instances",
            "db-clusters",
            "snapshots",
            "postgres-mysql-aurora",
            "xml-and-query-protocols"
        ]),
    );
    #[cfg(feature = "elasticache")]
    features.insert(
        "elasticache".into(),
        serde_json::json!([
            "cache-clusters",
            "replication-groups",
            "redis-memcached",
            "xml-and-query-protocols"
        ]),
    );
    #[cfg(feature = "redshift")]
    features.insert(
        "redshift".into(),
        serde_json::json!([
            "clusters",
            "snapshots",
            "data-warehousing",
            "xml-and-query-protocols"
        ]),
    );
    #[cfg(feature = "acm")]
    features.insert(
        "acm".into(),
        serde_json::json!([
            "request-certificate",
            "describe-certificate",
            "list-certificates",
            "x509-mocking",
            "dns-validation",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "wafv2")]
    features.insert(
        "wafv2".into(),
        serde_json::json!([
            "web-acls",
            "rules",
            "ip-sets",
            "alb-and-apigateway-associations",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "organizations")]
    features.insert(
        "organizations".into(),
        serde_json::json!([
            "organizations",
            "roots",
            "accounts",
            "organizational-units",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "pipes")]
    features.insert(
        "pipes".into(),
        serde_json::json!([
            "pipes",
            "enrichment",
            "target-routing",
            "start-stop",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "msk")]
    features.insert(
        "msk".into(),
        serde_json::json!([
            "clusters",
            "broker-nodes",
            "bootstrap-brokers",
            "kafka-configurations",
            "json-protocol"
        ]),
    );
    #[cfg(feature = "appsync")]
    features.insert(
        "appsync".into(),
        serde_json::json!([
            "graphql-apis",
            "api-keys",
            "schemas",
            "data-sources",
            "graphql-execution",
            "json-protocol"
        ]),
    );
    features.insert(
        "chaos".into(),
        serde_json::json!([
            "latency-injection",
            "jitter",
            "error-rate-simulation",
            "rule-limits",
            "service-filtering"
        ]),
    );

    let json_info = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "services": enabled_services(),
        "region": state.region,
        "account_id": state.account_id,
        "features": features,
    });

    (
        StatusCode::OK,
        [("content-type", "application/json")],
        json_info.to_string(),
    )
}

#[optimize(size)]
#[allow(dead_code)]
fn service_not_enabled_response(service: &str) -> Response<Body> {
    let payload = serde_json::json!({
        "error": "ServiceNotEnabled",
        "message": format!("AWS service '{}' is not enabled in this RustStack build. Recompile with `--features {}` or default features.", service, service),
    });
    Response::builder()
        .status(StatusCode::NOT_IMPLEMENTED)
        .header("content-type", "application/json")
        .body(Body::from(payload.to_string()))
        .unwrap()
}

#[optimize(speed)]
#[inline]
async fn gateway_handler(State(state): State<AppState>, req: Request<Body>) -> Response<Body> {
    let (parts, body) = req.into_parts();

    let body_bytes = match body.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(e) => {
            return Response::builder()
                .status(StatusCode::BAD_REQUEST)
                .body(Body::from(e.to_string()))
                .unwrap();
        }
    };

    // Browser auto-detection on root path
    if (parts.uri.path() == "/" || parts.uri.path().is_empty())
        && parts.method == axum::http::Method::GET
        && parts
            .headers
            .get("accept")
            .and_then(|a| a.to_str().ok())
            .unwrap_or("")
            .contains("text/html")
        && !parts.headers.contains_key("authorization")
        && !parts.headers.contains_key("x-amz-date")
    {
        return Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "text/html; charset=utf-8")
            .body(Body::from(crate::ui::EMBEDDED_UI_HTML))
            .unwrap();
    }

    // Check service classification with body peek for Form Query actions
    let service =
        Dispatcher::classify_request(&parts.method, &parts.uri, &parts.headers, Some(&body_bytes));

    // Only parse action and evaluate chaos rules when chaos rules are actually active
    if state.chaos_engine.has_active_rules() {
        let action_opt: Option<std::borrow::Cow<'_, str>> = if let Some(target_str) = parts
            .headers
            .get("x-amz-target")
            .and_then(|t| t.to_str().ok())
        {
            if let Some(pos) = target_str.rfind('.') {
                Some(std::borrow::Cow::Borrowed(&target_str[pos + 1..]))
            } else {
                Some(std::borrow::Cow::Borrowed(target_str))
            }
        } else if let Some(query) = parts.uri.query() {
            form_urlencoded::parse(query.as_bytes())
                .find(|(k, _)| k.eq_ignore_ascii_case("Action"))
                .map(|(_, v)| v)
        } else if parts
            .headers
            .get("content-type")
            .and_then(|ct| ct.to_str().ok())
            .unwrap_or("")
            .starts_with("application/x-www-form-urlencoded")
        {
            form_urlencoded::parse(&body_bytes)
                .find(|(k, _)| k.eq_ignore_ascii_case("Action"))
                .map(|(_, v)| v)
        } else {
            None
        };

        let decision =
            state
                .chaos_engine
                .evaluate(service, action_opt.as_deref(), parts.uri.path());

        match decision {
            ChaosDecision::PassThrough { latency_ms } => {
                if let Some(ms) = latency_ms {
                    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
                }
            }
            ChaosDecision::InjectError {
                status,
                code,
                message,
                latency_ms,
            } => {
                if let Some(ms) = latency_ms {
                    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
                }
                let request_id = uuid::Uuid::new_v4().to_string();
                return ChaosEngine::format_error_response(
                    service,
                    status,
                    &code,
                    &message,
                    &request_id,
                );
            }
        }
    }

    match service {
        #[cfg(feature = "s3")]
        AwsService::S3 => {
            let req = Request::from_parts(parts, Body::from(body_bytes));
            handle_s3_request(state.s3_storage.clone(), req).await
        }
        #[cfg(not(feature = "s3"))]
        AwsService::S3 => service_not_enabled_response("s3"),

        #[cfg(feature = "sqs")]
        AwsService::Sqs => {
            let req = Request::from_parts(parts, Body::from(body_bytes));
            handle_sqs_request(state.sqs_engine.clone(), req).await
        }
        #[cfg(not(feature = "sqs"))]
        AwsService::Sqs => service_not_enabled_response("sqs"),

        #[cfg(feature = "sns")]
        AwsService::Sns => {
            let req = Request::from_parts(parts, Body::from(body_bytes));
            handle_sns_request(state.sns_engine.clone(), req).await
        }
        #[cfg(not(feature = "sns"))]
        AwsService::Sns => service_not_enabled_response("sns"),

        #[cfg(feature = "events")]
        AwsService::EventBridge => {
            let req = Request::from_parts(parts, Body::from(body_bytes));
            handle_eventbridge_request(state.eventbridge_engine.clone(), req).await
        }
        #[cfg(not(feature = "events"))]
        AwsService::EventBridge => service_not_enabled_response("events"),

        #[cfg(feature = "ssm")]
        AwsService::Ssm => {
            let req = Request::from_parts(parts, Body::from(body_bytes));
            handle_ssm_request(state.ssm_engine.clone(), req).await
        }
        #[cfg(not(feature = "ssm"))]
        AwsService::Ssm => service_not_enabled_response("ssm"),

        #[cfg(feature = "secretsmanager")]
        AwsService::SecretsManager => {
            let req = Request::from_parts(parts, Body::from(body_bytes));
            handle_secretsmanager_request(state.secretsmanager_engine.clone(), req).await
        }
        #[cfg(not(feature = "secretsmanager"))]
        AwsService::SecretsManager => service_not_enabled_response("secretsmanager"),

        #[cfg(feature = "sts")]
        AwsService::Sts => {
            let req = Request::from_parts(parts, Body::from(body_bytes));
            handle_sts_request(state.sts_engine.clone(), req).await
        }
        #[cfg(not(feature = "sts"))]
        AwsService::Sts => service_not_enabled_response("sts"),

        #[cfg(feature = "dynamodb")]
        AwsService::DynamoDb | AwsService::DynamoDbStreams => {
            let req = Request::from_parts(parts, Body::from(body_bytes));
            handle_dynamodb_request(state.dynamodb_engine.clone(), req).await
        }
        #[cfg(not(feature = "dynamodb"))]
        AwsService::DynamoDb | AwsService::DynamoDbStreams => {
            service_not_enabled_response("dynamodb")
        }

        #[cfg(feature = "kms")]
        AwsService::Kms => {
            handle_kms_request(State((*state.kms_state).clone()), parts.headers, body_bytes).await
        }
        #[cfg(not(feature = "kms"))]
        AwsService::Kms => service_not_enabled_response("kms"),

        #[cfg(feature = "logs")]
        AwsService::Logs => {
            handle_logs_request(
                State((*state.logs_state).clone()),
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "logs"))]
        AwsService::Logs => service_not_enabled_response("logs"),

        #[cfg(feature = "iam")]
        AwsService::Iam => {
            handle_iam_request(
                State((*state.iam_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "iam"))]
        AwsService::Iam => service_not_enabled_response("iam"),

        #[cfg(feature = "cloudwatch")]
        AwsService::CloudWatch => {
            handle_cloudwatch_request(
                State((*state.cloudwatch_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "cloudwatch"))]
        AwsService::CloudWatch => service_not_enabled_response("cloudwatch"),

        #[cfg(feature = "ses")]
        AwsService::Ses => {
            handle_ses_request(
                State((*state.ses_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "ses"))]
        AwsService::Ses => service_not_enabled_response("ses"),

        #[cfg(feature = "kinesis")]
        AwsService::Kinesis => {
            handle_kinesis_request(
                State((*state.kinesis_state).clone()),
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "kinesis"))]
        AwsService::Kinesis => service_not_enabled_response("kinesis"),

        #[cfg(feature = "lambda")]
        AwsService::Lambda => {
            handle_lambda_request(
                State((*state.lambda_state).clone()),
                parts.method,
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "lambda"))]
        AwsService::Lambda => service_not_enabled_response("lambda"),

        #[cfg(feature = "cognito")]
        AwsService::Cognito => {
            handle_cognito_request(
                State((*state.cognito_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "cognito"))]
        AwsService::Cognito => service_not_enabled_response("cognito"),

        #[cfg(feature = "apigateway")]
        AwsService::ApiGateway => {
            handle_apigateway_request(
                State((*state.apigateway_state).clone()),
                parts.method,
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "apigateway"))]
        AwsService::ApiGateway => service_not_enabled_response("apigateway"),

        #[cfg(feature = "route53")]
        AwsService::Route53 => {
            handle_route53_request(
                State((*state.route53_state).clone()),
                parts.method,
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "route53"))]
        AwsService::Route53 => service_not_enabled_response("route53"),

        #[cfg(feature = "stepfunctions")]
        AwsService::StepFunctions => {
            handle_stepfunctions_request(
                State((*state.stepfunctions_state).clone()),
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "stepfunctions"))]
        AwsService::StepFunctions => service_not_enabled_response("stepfunctions"),

        #[cfg(feature = "cloudformation")]
        AwsService::CloudFormation => {
            handle_cloudformation_request(
                State((*state.cloudformation_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "cloudformation"))]
        AwsService::CloudFormation => service_not_enabled_response("cloudformation"),

        #[cfg(feature = "ecr")]
        AwsService::Ecr => {
            handle_ecr_request(State((*state.ecr_state).clone()), parts.headers, body_bytes).await
        }
        #[cfg(not(feature = "ecr"))]
        AwsService::Ecr => service_not_enabled_response("ecr"),

        #[cfg(feature = "ecs")]
        AwsService::Ecs => {
            handle_ecs_request(State((*state.ecs_state).clone()), parts.headers, body_bytes).await
        }
        #[cfg(not(feature = "ecs"))]
        AwsService::Ecs => service_not_enabled_response("ecs"),

        #[cfg(feature = "ec2")]
        AwsService::Ec2 => {
            handle_ec2_request(
                State((*state.ec2_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "ec2"))]
        AwsService::Ec2 => service_not_enabled_response("ec2"),

        #[cfg(feature = "elbv2")]
        AwsService::Elbv2 => {
            handle_elbv2_request(
                State((*state.elbv2_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "elbv2"))]
        AwsService::Elbv2 => service_not_enabled_response("elbv2"),

        #[cfg(feature = "bedrock")]
        AwsService::Bedrock => {
            handle_bedrock_request(
                State((*state.bedrock_state).clone()),
                parts.method,
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "bedrock"))]
        AwsService::Bedrock => service_not_enabled_response("bedrock"),

        #[cfg(feature = "opensearch")]
        AwsService::OpenSearch => {
            handle_opensearch_request(
                State((*state.opensearch_state).clone()),
                parts.method,
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "opensearch"))]
        AwsService::OpenSearch => service_not_enabled_response("opensearch"),

        #[cfg(feature = "athena")]
        AwsService::Athena => {
            handle_athena_request(
                State((*state.athena_state).clone()),
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "athena"))]
        AwsService::Athena => service_not_enabled_response("athena"),

        #[cfg(feature = "rds")]
        AwsService::Rds => {
            handle_rds_request(
                State((*state.rds_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "rds"))]
        AwsService::Rds => service_not_enabled_response("rds"),

        #[cfg(feature = "elasticache")]
        AwsService::ElastiCache => {
            handle_elasticache_request(
                State((*state.elasticache_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "elasticache"))]
        AwsService::ElastiCache => service_not_enabled_response("elasticache"),

        #[cfg(feature = "redshift")]
        AwsService::Redshift => {
            handle_redshift_request(
                State((*state.redshift_state).clone()),
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "redshift"))]
        AwsService::Redshift => service_not_enabled_response("redshift"),

        #[cfg(feature = "acm")]
        AwsService::Acm => {
            handle_acm_request(State((*state.acm_state).clone()), parts.headers, body_bytes).await
        }
        #[cfg(not(feature = "acm"))]
        AwsService::Acm => service_not_enabled_response("acm"),

        #[cfg(feature = "wafv2")]
        AwsService::WafV2 => {
            handle_wafv2_request(
                State((*state.wafv2_state).clone()),
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "wafv2"))]
        AwsService::WafV2 => service_not_enabled_response("wafv2"),

        #[cfg(feature = "organizations")]
        AwsService::Organizations => {
            handle_organizations_request(
                State((*state.organizations_state).clone()),
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "organizations"))]
        AwsService::Organizations => service_not_enabled_response("organizations"),

        #[cfg(feature = "pipes")]
        AwsService::Pipes => {
            handle_pipes_request(
                State((*state.pipes_state).clone()),
                parts.method,
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "pipes"))]
        AwsService::Pipes => service_not_enabled_response("pipes"),

        #[cfg(feature = "msk")]
        AwsService::Msk => {
            handle_msk_request(
                State((*state.msk_state).clone()),
                parts.method,
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "msk"))]
        AwsService::Msk => service_not_enabled_response("msk"),

        #[cfg(feature = "appsync")]
        AwsService::AppSync => {
            handle_appsync_request(
                State((*state.appsync_state).clone()),
                parts.method,
                parts.uri,
                parts.headers,
                body_bytes,
            )
            .await
        }
        #[cfg(not(feature = "appsync"))]
        AwsService::AppSync => service_not_enabled_response("appsync"),

        AwsService::Internal => Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "application/json")
            .body(Body::from(r#"{"status":"healthy","service":"ruststack"}"#))
            .unwrap(),

        #[cfg(feature = "s3")]
        AwsService::Unknown => {
            let req = Request::from_parts(parts, Body::from(body_bytes));
            handle_s3_request(state.s3_storage.clone(), req).await
        }
        #[cfg(not(feature = "s3"))]
        AwsService::Unknown => service_not_enabled_response("s3"),
    }
}
