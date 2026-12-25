use crate::types::AwsService;
use http::{HeaderMap, Method, Uri};

pub struct Dispatcher;

impl Dispatcher {
    #[optimize(speed)]
    pub fn classify_request(
        _method: &Method,
        uri: &Uri,
        headers: &HeaderMap,
        body_peek: Option<&[u8]>,
    ) -> AwsService {
        let path = uri.path();

        // 1. Internal endpoints
        if path == "/_ruststack/health"
            || path == "/_ruststack/info"
            || path == "/health"
            || path == "/ping"
        {
            return AwsService::Internal;
        }

        // 2. Check x-amz-target header (O(1) match on target prefix before '.')
        if let Some(target) = headers.get("x-amz-target").and_then(|v| v.to_str().ok()) {
            let prefix = target.split('.').next().unwrap_or(target);
            match prefix {
                "AmazonSQS" => return AwsService::Sqs,
                "AmazonSNS" => return AwsService::Sns,
                "AWSEvents" | "AmazonEventBridge" | "EventBridge" => {
                    return AwsService::EventBridge
                }
                "AmazonSSM" => return AwsService::Ssm,
                "secretsmanager" => return AwsService::SecretsManager,
                "AWSSecurityTokenServiceV20110615" | "STS" => return AwsService::Sts,
                "DynamoDB_20120810" | "DynamoDB" => return AwsService::DynamoDb,
                "TrentService" | "KMS" => return AwsService::Kms,
                "Logs_20140328" | "Logs" => return AwsService::Logs,
                "AWSIdentityManagement" | "IAM" => return AwsService::Iam,
                "Kinesis_20131202" | "Kinesis" => return AwsService::Kinesis,
                "DynamoDBStreams_20120810" | "DynamoDBStreams" => {
                    return AwsService::DynamoDbStreams
                }
                "GraniteServiceVersion20100801" | "CloudWatch_20100801" | "CloudWatch" => {
                    return AwsService::CloudWatch
                }
                "SimpleEmailService" | "SES" => return AwsService::Ses,
                "AWSLambda" | "Lambda" => return AwsService::Lambda,
                "AWSCognitoIdentityProviderService" | "Cognito" => return AwsService::Cognito,
                "AWSStepFunctions" | "StepFunctions" => return AwsService::StepFunctions,
                "AmazonEC2ContainerRegistry_V20150921" | "ECR" => return AwsService::Ecr,
                "AmazonEC2ContainerServiceV20141113" | "ECS" => return AwsService::Ecs,
                "AmazonAthena" | "Athena" => return AwsService::Athena,
                "AmazonBedrockControlPlaneService" | "Bedrock" => return AwsService::Bedrock,
                "CertificateManager" | "ACM" => return AwsService::Acm,
                "AWSWAF_20190729" | "WAF" => return AwsService::WafV2,
                "AWSOrganizationsV20161128" | "Organizations" => return AwsService::Organizations,
                "Pipes" | "pipes" => return AwsService::Pipes,
                "Kafka" | "kafka" => return AwsService::Msk,
                "AppSync" | "appsync" => return AwsService::AppSync,
                _ => {
                    // Fallback prefix checks for versioned/suffixed target names
                    if let Some(svc) = classify_target_prefix(prefix) {
                        return svc;
                    }
                }
            }
        }

        // 3. Check Authorization header (AWS SigV4 credential scope: .../us-east-1/<service>/aws4_request)
        if let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
            if let Some(service) = extract_service_from_auth(auth) {
                match service {
                    "s3" => return AwsService::S3,
                    "sqs" => return AwsService::Sqs,
                    "sns" => return AwsService::Sns,
                    "events" | "eventbridge" => return AwsService::EventBridge,
                    "ssm" => return AwsService::Ssm,
                    "secretsmanager" => return AwsService::SecretsManager,
                    "sts" => return AwsService::Sts,
                    "dynamodb" => return AwsService::DynamoDb,
                    "kms" => return AwsService::Kms,
                    "logs" => return AwsService::Logs,
                    "iam" => return AwsService::Iam,
                    "ses" | "email" => return AwsService::Ses,
                    "kinesis" => return AwsService::Kinesis,
                    "lambda" => return AwsService::Lambda,
                    "monitoring" | "cloudwatch" => return AwsService::CloudWatch,
                    "dynamodbstreams" => return AwsService::DynamoDbStreams,
                    "cognito-idp" | "cognito" => return AwsService::Cognito,
                    "apigateway" => return AwsService::ApiGateway,
                    "route53" => return AwsService::Route53,
                    "states" | "stepfunctions" => return AwsService::StepFunctions,
                    "cloudformation" => return AwsService::CloudFormation,
                    "ecr" => return AwsService::Ecr,
                    "ecs" => return AwsService::Ecs,
                    "ec2" => return AwsService::Ec2,
                    "elasticloadbalancing" | "elbv2" | "elb" => return AwsService::Elbv2,
                    "bedrock" | "bedrock-runtime" => return AwsService::Bedrock,
                    "es" | "opensearch" => return AwsService::OpenSearch,
                    "athena" => return AwsService::Athena,
                    "rds" => return AwsService::Rds,
                    "elasticache" => return AwsService::ElastiCache,
                    "redshift" => return AwsService::Redshift,
                    "acm" => return AwsService::Acm,
                    "wafv2" | "waf-regional" | "waf" => return AwsService::WafV2,
                    "organizations" => return AwsService::Organizations,
                    "pipes" => return AwsService::Pipes,
                    "kafka" => return AwsService::Msk,
                    "appsync" => return AwsService::AppSync,
                    _ => {}
                }
            }
        }

        // 4. Check Host header for virtual hosting
        if let Some(host) = headers.get("host").and_then(|v| v.to_str().ok()) {
            let host_clean = host.split(':').next().unwrap_or(host);
            if host_clean.contains(".s3.") || host_clean.starts_with("s3.") {
                return AwsService::S3;
            }
            if host_clean.contains(".sqs.") || host_clean.starts_with("sqs.") {
                return AwsService::Sqs;
            }
            if host_clean.contains(".sns.") || host_clean.starts_with("sns.") {
                return AwsService::Sns;
            }
            if host_clean.contains(".events.")
                || host_clean.starts_with("events.")
                || host_clean.contains(".eventbridge.")
                || host_clean.starts_with("eventbridge.")
            {
                return AwsService::EventBridge;
            }
            if host_clean.contains(".ssm.") || host_clean.starts_with("ssm.") {
                return AwsService::Ssm;
            }
            if host_clean.contains(".secretsmanager.") || host_clean.starts_with("secretsmanager.")
            {
                return AwsService::SecretsManager;
            }
            if host_clean.contains(".sts.") || host_clean.starts_with("sts.") {
                return AwsService::Sts;
            }
            if host_clean.contains(".dynamodb.") || host_clean.starts_with("dynamodb.") {
                return AwsService::DynamoDb;
            }
            if host_clean.contains(".kms.") || host_clean.starts_with("kms.") {
                return AwsService::Kms;
            }
            if host_clean.contains(".logs.") || host_clean.starts_with("logs.") {
                return AwsService::Logs;
            }
            if host_clean.contains(".iam.") || host_clean.starts_with("iam.") {
                return AwsService::Iam;
            }
            if host_clean.contains(".email.")
                || host_clean.starts_with("email.")
                || host_clean.contains(".ses.")
                || host_clean.starts_with("ses.")
            {
                return AwsService::Ses;
            }
            if host_clean.contains(".kinesis.") || host_clean.starts_with("kinesis.") {
                return AwsService::Kinesis;
            }
            if host_clean.contains(".lambda.") || host_clean.starts_with("lambda.") {
                return AwsService::Lambda;
            }
            if host_clean.contains(".monitoring.")
                || host_clean.starts_with("monitoring.")
                || host_clean.contains(".cloudwatch.")
                || host_clean.starts_with("cloudwatch.")
            {
                return AwsService::CloudWatch;
            }
            // Check for S3 bucket subdomain style like bucket.localhost
            if host_clean.ends_with(".localhost")
                && !host_clean.starts_with("localhost")
                && !host_clean.starts_with("sns")
                && !host_clean.starts_with("sqs")
                && !host_clean.starts_with("events")
                && !host_clean.starts_with("ssm")
                && !host_clean.starts_with("secretsmanager")
                && !host_clean.starts_with("sts")
                && !host_clean.starts_with("dynamodb")
                && !host_clean.starts_with("kms")
                && !host_clean.starts_with("logs")
                && !host_clean.starts_with("iam")
                && !host_clean.starts_with("ses")
                && !host_clean.starts_with("email")
                && !host_clean.starts_with("kinesis")
                && !host_clean.starts_with("lambda")
                && !host_clean.starts_with("monitoring")
                && !host_clean.starts_with("cloudwatch")
            {
                return AwsService::S3;
            }
        }

        // 5. Check URL path patterns
        if path.starts_with("/2015-03-31/functions") {
            return AwsService::Lambda;
        }
        if path.ends_with("/.well-known/jwks.json") || path == "/.well-known/jwks.json" {
            return AwsService::Cognito;
        }
        if path.starts_with("/restapis") || path.starts_with("/execute-api") {
            return AwsService::ApiGateway;
        }
        if path.starts_with("/2013-04-01") || path.starts_with("/hostedzone") {
            return AwsService::Route53;
        }

        let mut segments = path.trim_matches('/').split('/').filter(|s| !s.is_empty());
        if let Some(first) = segments.next() {
            let has_second = segments.next().is_some();
            // 10-hex digit API Gateway ID e.g. /{api_id}/{stage}/...
            if has_second && first.len() == 10 && first.bytes().all(|b| b.is_ascii_hexdigit()) {
                return AwsService::ApiGateway;
            }
            // 12-digit AWS account number for SQS queue URL
            if first.len() == 12 && first.bytes().all(|b| b.is_ascii_digit()) {
                return AwsService::Sqs;
            }
            match first {
                "queue" | "queues" => return AwsService::Sqs,
                "sns" | "topics" => return AwsService::Sns,
                "events" | "eventbridge" => return AwsService::EventBridge,
                "ssm" => return AwsService::Ssm,
                "secretsmanager" => return AwsService::SecretsManager,
                "sts" => return AwsService::Sts,
                "dynamodb" => return AwsService::DynamoDb,
                "ses" => return AwsService::Ses,
                "kinesis" => return AwsService::Kinesis,
                "lambda" => return AwsService::Lambda,
                "cloudwatch" | "monitoring" => return AwsService::CloudWatch,
                "cognito" | "cognito-idp" => return AwsService::Cognito,
                "route53" => return AwsService::Route53,
                "states" | "stepfunctions" => return AwsService::StepFunctions,
                "cloudformation" => return AwsService::CloudFormation,
                "ecr" => return AwsService::Ecr,
                "ecs" => return AwsService::Ecs,
                "ec2" => return AwsService::Ec2,
                "elasticloadbalancing" | "elbv2" | "elb" => return AwsService::Elbv2,
                "foundation-models" | "model" | "bedrock" => return AwsService::Bedrock,
                "opensearch" => return AwsService::OpenSearch,
                "2021-01-01" if path.contains("/opensearch/") => return AwsService::OpenSearch,
                "2015-01-01" if path.contains("/es/") => return AwsService::OpenSearch,
                "athena" => return AwsService::Athena,
                "rds" => return AwsService::Rds,
                "elasticache" => return AwsService::ElastiCache,
                "redshift" => return AwsService::Redshift,
                "acm" => return AwsService::Acm,
                "wafv2" | "waf" => return AwsService::WafV2,
                "organizations" => return AwsService::Organizations,
                "pipes" => return AwsService::Pipes,
                "kafka" => return AwsService::Msk,
                "appsync" => return AwsService::AppSync,
                "v1" if path.starts_with("/v1/pipes") => return AwsService::Pipes,
                "v1" if path.starts_with("/v1/clusters") => return AwsService::Msk,
                "v1" if path.starts_with("/v1/apis") => return AwsService::AppSync,
                _ => {}
            }
        }

        // 6. Check Query Parameters for SQS, SNS, STS, IAM, SES, CloudWatch, CloudFormation, EC2, ELBv2, RDS, ElastiCache, Redshift Actions
        if let Some(query) = uri.query() {
            if query.contains("Action=") {
                let params = form_urlencoded::parse(query.as_bytes());
                for (k, v) in params {
                    if k == "Action" {
                        if is_sqs_action(&v) {
                            return AwsService::Sqs;
                        }
                        if is_sns_action(&v) {
                            return AwsService::Sns;
                        }
                        if is_sts_action(&v) {
                            return AwsService::Sts;
                        }
                        if is_iam_action(&v) {
                            return AwsService::Iam;
                        }
                        if is_ses_action(&v) {
                            return AwsService::Ses;
                        }
                        if is_cloudwatch_action(&v) {
                            return AwsService::CloudWatch;
                        }
                        if is_cloudformation_action(&v) {
                            return AwsService::CloudFormation;
                        }
                        if is_ec2_action(&v) {
                            return AwsService::Ec2;
                        }
                        if is_elbv2_action(&v) {
                            return AwsService::Elbv2;
                        }
                        if is_rds_action(&v) {
                            return AwsService::Rds;
                        }
                        if is_elasticache_action(&v) {
                            return AwsService::ElastiCache;
                        }
                        if is_redshift_action(&v) {
                            return AwsService::Redshift;
                        }
                    }
                }
            }
        }

        // 7. Check Form Body peek for Actions (POST urlencoded)
        if let Some(body) = body_peek {
            if let Ok(body_str) = std::str::from_utf8(body) {
                if body_str.contains("Action=") {
                    let params = form_urlencoded::parse(body);
                    for (k, v) in params {
                        if k == "Action" {
                            if is_sqs_action(&v) {
                                return AwsService::Sqs;
                            }
                            if is_sns_action(&v) {
                                return AwsService::Sns;
                            }
                            if is_sts_action(&v) {
                                return AwsService::Sts;
                            }
                            if is_iam_action(&v) {
                                return AwsService::Iam;
                            }
                            if is_ses_action(&v) {
                                return AwsService::Ses;
                            }
                            if is_cloudwatch_action(&v) {
                                return AwsService::CloudWatch;
                            }
                            if is_cloudformation_action(&v) {
                                return AwsService::CloudFormation;
                            }
                            if is_ec2_action(&v) {
                                return AwsService::Ec2;
                            }
                            if is_elbv2_action(&v) {
                                return AwsService::Elbv2;
                            }
                            if is_rds_action(&v) {
                                return AwsService::Rds;
                            }
                            if is_elasticache_action(&v) {
                                return AwsService::ElastiCache;
                            }
                            if is_redshift_action(&v) {
                                return AwsService::Redshift;
                            }
                        }
                    }
                }
            }
        }

        // Default to S3 for REST path-style operations (e.g. GET /bucket, PUT /bucket/key, etc.)
        AwsService::S3
    }
}

#[cold]
fn classify_target_prefix(prefix: &str) -> Option<AwsService> {
    if prefix.starts_with("AmazonSQS") {
        return Some(AwsService::Sqs);
    }
    if prefix.starts_with("AmazonSNS") {
        return Some(AwsService::Sns);
    }
    if prefix.starts_with("AWSEvents")
        || prefix.starts_with("AmazonEventBridge")
        || prefix.starts_with("EventBridge")
    {
        return Some(AwsService::EventBridge);
    }
    if prefix.starts_with("AmazonSSM") {
        return Some(AwsService::Ssm);
    }
    if prefix.starts_with("secretsmanager") {
        return Some(AwsService::SecretsManager);
    }
    if prefix.starts_with("AWSSecurityTokenServiceV20110615") || prefix.starts_with("STS") {
        return Some(AwsService::Sts);
    }
    if prefix.starts_with("DynamoDBStreams") {
        return Some(AwsService::DynamoDbStreams);
    }
    if prefix.starts_with("DynamoDB") {
        return Some(AwsService::DynamoDb);
    }
    if prefix.starts_with("TrentService") || prefix.starts_with("KMS") {
        return Some(AwsService::Kms);
    }
    if prefix.starts_with("Logs") {
        return Some(AwsService::Logs);
    }
    if prefix.starts_with("AWSIdentityManagement") || prefix.starts_with("IAM") {
        return Some(AwsService::Iam);
    }
    if prefix.starts_with("Kinesis") {
        return Some(AwsService::Kinesis);
    }
    if prefix.starts_with("GraniteServiceVersion20100801") || prefix.starts_with("CloudWatch") {
        return Some(AwsService::CloudWatch);
    }
    if prefix.starts_with("SimpleEmailService") || prefix.starts_with("SES") {
        return Some(AwsService::Ses);
    }
    if prefix.starts_with("AWSLambda") || prefix.starts_with("Lambda") {
        return Some(AwsService::Lambda);
    }
    if prefix.starts_with("AWSCognitoIdentityProviderService") || prefix.starts_with("Cognito") {
        return Some(AwsService::Cognito);
    }
    if prefix.starts_with("AWSStepFunctions") || prefix.starts_with("StepFunctions") {
        return Some(AwsService::StepFunctions);
    }
    if prefix.starts_with("AmazonEC2ContainerRegistry_V20150921") || prefix.starts_with("ECR") {
        return Some(AwsService::Ecr);
    }
    if prefix.starts_with("AmazonEC2ContainerServiceV20141113") || prefix.starts_with("ECS") {
        return Some(AwsService::Ecs);
    }
    if prefix.starts_with("AmazonAthena") || prefix.starts_with("Athena") {
        return Some(AwsService::Athena);
    }
    if prefix.starts_with("AmazonBedrockControlPlaneService") || prefix.starts_with("Bedrock") {
        return Some(AwsService::Bedrock);
    }
    if prefix.starts_with("CertificateManager") || prefix.starts_with("ACM") {
        return Some(AwsService::Acm);
    }
    if prefix.starts_with("AWSWAF_20190729") || prefix.starts_with("WAF") {
        return Some(AwsService::WafV2);
    }
    if prefix.starts_with("AWSOrganizationsV20161128") || prefix.starts_with("Organizations") {
        return Some(AwsService::Organizations);
    }
    if prefix.starts_with("Pipes") || prefix.starts_with("pipes") {
        return Some(AwsService::Pipes);
    }
    if prefix.starts_with("Kafka") || prefix.starts_with("kafka") {
        return Some(AwsService::Msk);
    }
    if prefix.starts_with("AppSync") || prefix.starts_with("appsync") {
        return Some(AwsService::AppSync);
    }
    None
}

#[inline]
fn extract_service_from_auth(auth: &str) -> Option<&str> {
    // AWS4-HMAC-SHA256 Credential=AKIA.../20260830/us-east-1/s3/aws4_request
    let cred_start = auth.find("Credential=")?;
    let cred = &auth[cred_start + 11..];
    let cred_val = cred.split(',').next()?.trim();
    let mut rev = cred_val.rsplit('/');
    if rev.next() == Some("aws4_request") {
        let service = rev.next()?;
        // Verify there are at least 5 slash-separated segments total (3 more remaining)
        if rev.nth(2).is_some() {
            return Some(service);
        }
    }
    None
}

fn is_sqs_action(action: &str) -> bool {
    matches!(
        action,
        "CreateQueue"
            | "DeleteQueue"
            | "ListQueues"
            | "GetQueueUrl"
            | "GetQueueAttributes"
            | "SetQueueAttributes"
            | "PurgeQueue"
            | "SendMessage"
            | "SendMessageBatch"
            | "ReceiveMessage"
            | "DeleteMessage"
            | "DeleteMessageBatch"
            | "ChangeMessageVisibility"
            | "ChangeMessageVisibilityBatch"
            | "ListDeadLetterSourceQueues"
            | "AddPermission"
            | "RemovePermission"
            | "TagQueue"
            | "UntagQueue"
            | "ListQueueTags"
    )
}

fn is_sns_action(action: &str) -> bool {
    matches!(
        action,
        "CreateTopic"
            | "DeleteTopic"
            | "ListTopics"
            | "GetTopicAttributes"
            | "SetTopicAttributes"
            | "Subscribe"
            | "Unsubscribe"
            | "ListSubscriptions"
            | "ListSubscriptionsByTopic"
            | "Publish"
            | "PublishBatch"
            | "ConfirmSubscription"
            | "GetSubscriptionAttributes"
            | "SetSubscriptionAttributes"
            | "TagResource"
            | "UntagResource"
            | "ListTagsForResource"
    )
}

fn is_sts_action(action: &str) -> bool {
    matches!(
        action,
        "GetCallerIdentity"
            | "AssumeRole"
            | "AssumeRoleWithWebIdentity"
            | "AssumeRoleWithSAML"
            | "GetSessionToken"
            | "GetFederationToken"
            | "DecodeAuthorizationMessage"
    )
}

fn is_iam_action(action: &str) -> bool {
    matches!(
        action,
        "CreateRole"
            | "GetRole"
            | "DeleteRole"
            | "ListRoles"
            | "UpdateRole"
            | "CreatePolicy"
            | "GetPolicy"
            | "DeletePolicy"
            | "ListPolicies"
            | "AttachRolePolicy"
            | "DetachRolePolicy"
            | "ListAttachedRolePolicies"
            | "PutRolePolicy"
            | "GetRolePolicy"
            | "DeleteRolePolicy"
            | "ListRolePolicies"
            | "CreateUser"
            | "GetUser"
            | "DeleteUser"
            | "ListUsers"
            | "CreateAccessKey"
            | "ListAccessKeys"
            | "DeleteAccessKey"
            | "UpdateAccessKey"
            | "PutUserPolicy"
            | "GetUserPolicy"
            | "DeleteUserPolicy"
            | "ListUserPolicies"
    )
}

fn is_ses_action(action: &str) -> bool {
    matches!(
        action,
        "SendEmail"
            | "SendRawEmail"
            | "SendBulkTemplatedEmail"
            | "SendCustomVerificationEmail"
            | "VerifyEmailIdentity"
            | "VerifyDomainIdentity"
            | "VerifyDomainDkim"
            | "DeleteIdentity"
            | "ListIdentities"
            | "GetIdentityVerificationAttributes"
            | "GetSendQuota"
            | "GetSendStatistics"
            | "GetAccount"
    )
}

fn is_cloudwatch_action(action: &str) -> bool {
    matches!(
        action,
        "PutMetricData"
            | "GetMetricData"
            | "GetMetricStatistics"
            | "ListMetrics"
            | "PutMetricAlarm"
            | "DescribeAlarms"
            | "DescribeAlarmsForMetric"
            | "DeleteAlarms"
            | "SetAlarmState"
            | "EnableAlarmActions"
            | "DisableAlarmActions"
    )
}

fn is_cloudformation_action(action: &str) -> bool {
    matches!(
        action,
        "CreateStack"
            | "DescribeStacks"
            | "DescribeStackResources"
            | "DescribeStackEvents"
            | "GetTemplate"
            | "UpdateStack"
            | "DeleteStack"
            | "ListStacks"
            | "CreateChangeSet"
            | "DescribeChangeSet"
            | "ExecuteChangeSet"
            | "DeleteChangeSet"
    )
}

fn is_ec2_action(action: &str) -> bool {
    matches!(
        action,
        "CreateVpc"
            | "DescribeVpcs"
            | "DeleteVpc"
            | "CreateSubnet"
            | "DescribeSubnets"
            | "DeleteSubnet"
            | "CreateSecurityGroup"
            | "DescribeSecurityGroups"
            | "DeleteSecurityGroup"
            | "AuthorizeSecurityGroupIngress"
            | "RevokeSecurityGroupIngress"
            | "AuthorizeSecurityGroupEgress"
            | "RevokeSecurityGroupEgress"
            | "CreateKeyPair"
            | "DescribeKeyPairs"
            | "DeleteKeyPair"
            | "RunInstances"
            | "DescribeInstances"
            | "TerminateInstances"
            | "StartInstances"
            | "StopInstances"
            | "DescribeAvailabilityZones"
            | "DescribeImages"
            | "DescribeTags"
    )
}

fn is_elbv2_action(action: &str) -> bool {
    matches!(
        action,
        "CreateLoadBalancer"
            | "DescribeLoadBalancers"
            | "DeleteLoadBalancer"
            | "CreateTargetGroup"
            | "DescribeTargetGroups"
            | "DeleteTargetGroup"
            | "RegisterTargets"
            | "DeregisterTargets"
            | "DescribeTargetHealth"
            | "CreateListener"
            | "DescribeListeners"
            | "DeleteListener"
            | "CreateRule"
            | "DescribeRules"
            | "DeleteRule"
            | "AddTags"
            | "RemoveTags"
            | "DescribeTags"
    )
}

fn is_rds_action(action: &str) -> bool {
    matches!(
        action,
        "CreateDBInstance"
            | "DescribeDBInstances"
            | "DeleteDBInstance"
            | "CreateDBCluster"
            | "DescribeDBClusters"
            | "DeleteDBCluster"
            | "CreateDBSnapshot"
            | "DescribeDBSnapshots"
            | "DeleteDBSnapshot"
            | "ModifyDBInstance"
            | "RebootDBInstance"
            | "AddTagsToResource"
            | "ListTagsForResource"
            | "RemoveTagsFromResource"
    )
}

fn is_elasticache_action(action: &str) -> bool {
    matches!(
        action,
        "CreateCacheCluster"
            | "DescribeCacheClusters"
            | "DeleteCacheCluster"
            | "CreateReplicationGroup"
            | "DescribeReplicationGroups"
            | "DeleteReplicationGroup"
            | "ModifyCacheCluster"
            | "RebootCacheCluster"
            | "AddTagsToResource"
            | "ListTagsForResource"
            | "RemoveTagsFromResource"
    )
}

fn is_redshift_action(action: &str) -> bool {
    matches!(
        action,
        "CreateCluster"
            | "DescribeClusters"
            | "DeleteCluster"
            | "CreateClusterSnapshot"
            | "DescribeClusterSnapshots"
            | "DeleteClusterSnapshot"
            | "ModifyCluster"
            | "RebootCluster"
            | "CreateClusterSubnetGroup"
            | "DescribeClusterSubnetGroups"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::{HeaderMap, HeaderValue, Method, Uri};

    #[test]
    fn test_internal_dispatch() {
        let uri: Uri = "/_ruststack/health".parse().unwrap();
        let headers = HeaderMap::new();
        assert_eq!(
            Dispatcher::classify_request(&Method::GET, &uri, &headers, None),
            AwsService::Internal
        );
    }

    #[test]
    fn test_dynamodb_dispatch() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-amz-target",
            HeaderValue::from_static("DynamoDB_20120810.PutItem"),
        );
        let uri: Uri = "/".parse().unwrap();
        assert_eq!(
            Dispatcher::classify_request(&Method::POST, &uri, &headers, None),
            AwsService::DynamoDb
        );
    }
}
