use crate::app::{enabled_services, AppState};
use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, Response, StatusCode};
use chrono::{DateTime, Utc};
use http_body_util::BodyExt;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RustStackStateSnapshot {
    pub version: u32,
    pub created_at: DateTime<Utc>,
    pub region: String,
    pub account_id: String,
    #[cfg(feature = "s3")]
    pub s3: ruststack_s3::S3Snapshot,
    #[cfg(feature = "sqs")]
    pub sqs: ruststack_sqs::SqsSnapshot,
    #[cfg(feature = "sns")]
    pub sns: ruststack_sns::SnsSnapshot,
    #[cfg(feature = "events")]
    pub eventbridge: ruststack_eventbridge::EventBridgeSnapshot,
    #[cfg(feature = "ssm")]
    pub ssm: ruststack_ssm::SsmSnapshot,
    #[cfg(feature = "secretsmanager")]
    pub secretsmanager: ruststack_secretsmanager::SecretsManagerSnapshot,
    #[cfg(feature = "sts")]
    pub sts: ruststack_sts::StsSnapshot,
    #[cfg(feature = "dynamodb")]
    pub dynamodb: ruststack_dynamodb::DynamoDbSnapshot,
    #[cfg(feature = "kms")]
    pub kms: ruststack_kms::KmsStateSnapshot,
    #[cfg(feature = "logs")]
    pub logs: ruststack_logs::LogsStateSnapshot,
    #[cfg(feature = "iam")]
    pub iam: ruststack_iam::IamStateSnapshot,
    #[cfg(feature = "cloudwatch")]
    pub cloudwatch: ruststack_cloudwatch::CloudWatchSnapshot,
    #[cfg(feature = "ses")]
    pub ses: ruststack_ses::SesStateSnapshot,
    #[cfg(feature = "kinesis")]
    pub kinesis: ruststack_kinesis::KinesisStateSnapshot,
    #[cfg(feature = "lambda")]
    pub lambda: ruststack_lambda::LambdaStateSnapshot,
    #[cfg(feature = "cognito")]
    pub cognito: ruststack_cognito::CognitoStateSnapshot,
    #[cfg(feature = "apigateway")]
    pub apigateway: ruststack_apigateway::ApiGatewayStateSnapshot,
    #[cfg(feature = "route53")]
    pub route53: ruststack_route53::Route53StateSnapshot,
    #[cfg(feature = "stepfunctions")]
    pub stepfunctions: ruststack_stepfunctions::StepFunctionsStateSnapshot,
    #[cfg(feature = "cloudformation")]
    pub cloudformation: ruststack_cloudformation::CloudFormationStateSnapshot,
    #[cfg(feature = "ecr")]
    pub ecr: ruststack_ecr::EcrStateSnapshot,
    #[cfg(feature = "ecs")]
    pub ecs: ruststack_ecs::EcsStateSnapshot,
    #[cfg(feature = "ec2")]
    pub ec2: ruststack_ec2::Ec2StateSnapshot,
    #[cfg(feature = "elbv2")]
    pub elbv2: ruststack_elbv2::Elbv2StateSnapshot,
    #[cfg(feature = "bedrock")]
    pub bedrock: ruststack_bedrock::BedrockStateSnapshot,
    #[cfg(feature = "opensearch")]
    pub opensearch: ruststack_opensearch::OpenSearchStateSnapshot,
    #[cfg(feature = "athena")]
    pub athena: ruststack_athena::AthenaStateSnapshot,
    #[cfg(feature = "rds")]
    pub rds: ruststack_rds::RdsStateSnapshot,
    #[cfg(feature = "elasticache")]
    pub elasticache: ruststack_elasticache::ElastiCacheStateSnapshot,
    #[cfg(feature = "redshift")]
    pub redshift: ruststack_redshift::RedshiftStateSnapshot,
    #[cfg(feature = "acm")]
    pub acm: ruststack_acm::AcmStateSnapshot,
    #[cfg(feature = "wafv2")]
    pub wafv2: ruststack_wafv2::Wafv2StateSnapshot,
    #[cfg(feature = "organizations")]
    pub organizations: ruststack_organizations::OrganizationsStateSnapshot,
    #[cfg(feature = "pipes")]
    pub pipes: ruststack_pipes::PipesSnapshot,
    #[cfg(feature = "msk")]
    pub msk: ruststack_msk::MskSnapshot,
    #[cfg(feature = "appsync")]
    pub appsync: ruststack_appsync::AppSyncSnapshot,
}

impl AppState {
    #[optimize(size)]
    pub fn export_snapshot(&self) -> RustStackStateSnapshot {
        RustStackStateSnapshot {
            version: 1,
            created_at: Utc::now(),
            region: self.region.clone(),
            account_id: self.account_id.clone(),
            #[cfg(feature = "s3")]
            s3: self.s3_storage.dump_state(),
            #[cfg(feature = "sqs")]
            sqs: self.sqs_engine.dump_state(),
            #[cfg(feature = "sns")]
            sns: self.sns_engine.dump_state(),
            #[cfg(feature = "events")]
            eventbridge: self.eventbridge_engine.dump_state(),
            #[cfg(feature = "ssm")]
            ssm: self.ssm_engine.dump_state(),
            #[cfg(feature = "secretsmanager")]
            secretsmanager: self.secretsmanager_engine.dump_state(),
            #[cfg(feature = "sts")]
            sts: self.sts_engine.dump_state(),
            #[cfg(feature = "dynamodb")]
            dynamodb: self.dynamodb_engine.dump_state(),
            #[cfg(feature = "kms")]
            kms: self.kms_state.export_snapshot(),
            #[cfg(feature = "logs")]
            logs: self.logs_state.export_snapshot(),
            #[cfg(feature = "iam")]
            iam: self.iam_state.export_snapshot(),
            #[cfg(feature = "cloudwatch")]
            cloudwatch: self.cloudwatch_state.export_snapshot(),
            #[cfg(feature = "ses")]
            ses: self.ses_state.export_snapshot(),
            #[cfg(feature = "kinesis")]
            kinesis: self.kinesis_state.export_snapshot(),
            #[cfg(feature = "lambda")]
            lambda: self.lambda_state.export_snapshot(),
            #[cfg(feature = "cognito")]
            cognito: self.cognito_state.export_snapshot(),
            #[cfg(feature = "apigateway")]
            apigateway: self.apigateway_state.export_snapshot(),
            #[cfg(feature = "route53")]
            route53: self.route53_state.export_snapshot(),
            #[cfg(feature = "stepfunctions")]
            stepfunctions: self.stepfunctions_state.export_snapshot(),
            #[cfg(feature = "cloudformation")]
            cloudformation: self.cloudformation_state.export_snapshot(),
            #[cfg(feature = "ecr")]
            ecr: self.ecr_state.export_snapshot(),
            #[cfg(feature = "ecs")]
            ecs: self.ecs_state.export_snapshot(),
            #[cfg(feature = "ec2")]
            ec2: self.ec2_state.export_snapshot(),
            #[cfg(feature = "elbv2")]
            elbv2: self.elbv2_state.export_snapshot(),
            #[cfg(feature = "bedrock")]
            bedrock: self.bedrock_state.export_snapshot(),
            #[cfg(feature = "opensearch")]
            opensearch: self.opensearch_state.export_snapshot(),
            #[cfg(feature = "athena")]
            athena: self.athena_state.export_snapshot(),
            #[cfg(feature = "rds")]
            rds: self.rds_state.export_snapshot(),
            #[cfg(feature = "elasticache")]
            elasticache: self.elasticache_state.export_snapshot(),
            #[cfg(feature = "redshift")]
            redshift: self.redshift_state.export_snapshot(),
            #[cfg(feature = "acm")]
            acm: self.acm_state.export_snapshot(),
            #[cfg(feature = "wafv2")]
            wafv2: self.wafv2_state.export_snapshot(),
            #[cfg(feature = "organizations")]
            organizations: self.organizations_state.export_snapshot(),
            #[cfg(feature = "pipes")]
            pipes: self.pipes_state.export_snapshot(),
            #[cfg(feature = "msk")]
            msk: self.msk_state.export_snapshot(),
            #[cfg(feature = "appsync")]
            appsync: self.appsync_state.export_snapshot(),
        }
    }

    pub fn import_snapshot(&self, snapshot: RustStackStateSnapshot) {
        #[cfg(feature = "s3")]
        self.s3_storage.load_state(snapshot.s3);
        #[cfg(feature = "sqs")]
        self.sqs_engine.load_state(snapshot.sqs);
        #[cfg(feature = "sns")]
        self.sns_engine.load_state(snapshot.sns);
        #[cfg(feature = "events")]
        self.eventbridge_engine.load_state(snapshot.eventbridge);
        #[cfg(feature = "ssm")]
        self.ssm_engine.load_state(snapshot.ssm);
        #[cfg(feature = "secretsmanager")]
        self.secretsmanager_engine
            .load_state(snapshot.secretsmanager);
        #[cfg(feature = "sts")]
        self.sts_engine.load_state(snapshot.sts);
        #[cfg(feature = "dynamodb")]
        self.dynamodb_engine.load_state(snapshot.dynamodb);
        #[cfg(feature = "kms")]
        self.kms_state.import_snapshot(snapshot.kms);
        #[cfg(feature = "logs")]
        self.logs_state.import_snapshot(snapshot.logs);
        #[cfg(feature = "iam")]
        self.iam_state.import_snapshot(snapshot.iam);
        #[cfg(feature = "cloudwatch")]
        self.cloudwatch_state.import_snapshot(snapshot.cloudwatch);
        #[cfg(feature = "ses")]
        self.ses_state.import_snapshot(snapshot.ses);
        #[cfg(feature = "kinesis")]
        self.kinesis_state.import_snapshot(snapshot.kinesis);
        #[cfg(feature = "lambda")]
        self.lambda_state.import_snapshot(snapshot.lambda);
        #[cfg(feature = "cognito")]
        self.cognito_state.import_snapshot(snapshot.cognito);
        #[cfg(feature = "apigateway")]
        self.apigateway_state.import_snapshot(snapshot.apigateway);
        #[cfg(feature = "route53")]
        self.route53_state.import_snapshot(snapshot.route53);
        #[cfg(feature = "stepfunctions")]
        self.stepfunctions_state
            .import_snapshot(snapshot.stepfunctions);
        #[cfg(feature = "cloudformation")]
        self.cloudformation_state
            .import_snapshot(snapshot.cloudformation);
        #[cfg(feature = "ecr")]
        self.ecr_state.import_snapshot(snapshot.ecr);
        #[cfg(feature = "ecs")]
        self.ecs_state.import_snapshot(snapshot.ecs);
        #[cfg(feature = "ec2")]
        self.ec2_state.import_snapshot(snapshot.ec2);
        #[cfg(feature = "elbv2")]
        self.elbv2_state.import_snapshot(snapshot.elbv2);
        #[cfg(feature = "bedrock")]
        self.bedrock_state.import_snapshot(snapshot.bedrock);
        #[cfg(feature = "opensearch")]
        self.opensearch_state.import_snapshot(snapshot.opensearch);
        #[cfg(feature = "athena")]
        self.athena_state.import_snapshot(snapshot.athena);
        #[cfg(feature = "rds")]
        self.rds_state.import_snapshot(snapshot.rds);
        #[cfg(feature = "elasticache")]
        self.elasticache_state.import_snapshot(snapshot.elasticache);
        #[cfg(feature = "redshift")]
        self.redshift_state.import_snapshot(snapshot.redshift);
        #[cfg(feature = "acm")]
        self.acm_state.import_snapshot(snapshot.acm);
        #[cfg(feature = "wafv2")]
        self.wafv2_state.import_snapshot(snapshot.wafv2);
        #[cfg(feature = "organizations")]
        self.organizations_state
            .import_snapshot(snapshot.organizations);
        #[cfg(feature = "pipes")]
        self.pipes_state.import_snapshot(snapshot.pipes);
        #[cfg(feature = "msk")]
        self.msk_state.import_snapshot(snapshot.msk);
        #[cfg(feature = "appsync")]
        self.appsync_state.import_snapshot(snapshot.appsync);
        let _ = snapshot;
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResetStateRequest {
    pub services: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DumpStateRequest {
    pub file_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LoadStateRequest {
    pub file_path: Option<String>,
    pub snapshot: Option<RustStackStateSnapshot>,
}

pub async fn state_reset_handler(
    State(state): State<AppState>,
    req: Request<Body>,
) -> Response<Body> {
    let body_bytes = match req.into_body().collect().await {
        Ok(c) => c.to_bytes(),
        Err(e) => {
            return Response::builder()
                .status(StatusCode::BAD_REQUEST)
                .body(Body::from(e.to_string()))
                .unwrap();
        }
    };

    let reset_req: ResetStateRequest = if !body_bytes.is_empty() {
        serde_json::from_slice(&body_bytes).unwrap_or_default()
    } else {
        ResetStateRequest::default()
    };

    let target_services = match reset_req.services {
        Some(ref list) if !list.is_empty() => list.clone(),
        _ => enabled_services()
            .into_iter()
            .filter(|&s| s != "dynamodbstreams")
            .map(|s| if s == "events" { "eventbridge" } else { s })
            .map(String::from)
            .collect(),
    };

    let _ = &state;
    for svc in &target_services {
        match svc.to_lowercase().as_str() {
            #[cfg(feature = "s3")]
            "s3" => state.s3_storage.reset(),
            #[cfg(feature = "sqs")]
            "sqs" => state.sqs_engine.reset(),
            #[cfg(feature = "sns")]
            "sns" => state.sns_engine.reset(),
            #[cfg(feature = "events")]
            "eventbridge" | "events" => state.eventbridge_engine.reset(),
            #[cfg(feature = "ssm")]
            "ssm" => state.ssm_engine.reset(),
            #[cfg(feature = "secretsmanager")]
            "secretsmanager" => state.secretsmanager_engine.reset(),
            #[cfg(feature = "sts")]
            "sts" => state.sts_engine.reset(),
            #[cfg(feature = "dynamodb")]
            "dynamodb" => state.dynamodb_engine.reset(),
            #[cfg(feature = "kms")]
            "kms" => state.kms_state.reset(),
            #[cfg(feature = "logs")]
            "logs" => state.logs_state.reset(),
            #[cfg(feature = "iam")]
            "iam" => state.iam_state.reset(),
            #[cfg(feature = "cloudwatch")]
            "cloudwatch" => state.cloudwatch_state.reset(),
            #[cfg(feature = "ses")]
            "ses" => state.ses_state.reset(),
            #[cfg(feature = "kinesis")]
            "kinesis" => state.kinesis_state.reset(),
            #[cfg(feature = "lambda")]
            "lambda" => state.lambda_state.reset(),
            #[cfg(feature = "cognito")]
            "cognito" | "cognito-idp" => state.cognito_state.reset(),
            #[cfg(feature = "apigateway")]
            "apigateway" => state.apigateway_state.reset(),
            #[cfg(feature = "route53")]
            "route53" => state.route53_state.reset(),
            #[cfg(feature = "stepfunctions")]
            "stepfunctions" | "states" => state.stepfunctions_state.reset(),
            #[cfg(feature = "cloudformation")]
            "cloudformation" => state.cloudformation_state.reset(),
            #[cfg(feature = "ecr")]
            "ecr" => state.ecr_state.reset(),
            #[cfg(feature = "ecs")]
            "ecs" => state.ecs_state.reset(),
            #[cfg(feature = "ec2")]
            "ec2" => state.ec2_state.reset(),
            #[cfg(feature = "elbv2")]
            "elbv2" | "elasticloadbalancing" => state.elbv2_state.reset(),
            #[cfg(feature = "bedrock")]
            "bedrock" => state.bedrock_state.reset(),
            #[cfg(feature = "opensearch")]
            "opensearch" | "es" => state.opensearch_state.reset(),
            #[cfg(feature = "athena")]
            "athena" => state.athena_state.reset(),
            #[cfg(feature = "rds")]
            "rds" => state.rds_state.reset(),
            #[cfg(feature = "elasticache")]
            "elasticache" => state.elasticache_state.reset(),
            #[cfg(feature = "redshift")]
            "redshift" => state.redshift_state.reset(),
            #[cfg(feature = "acm")]
            "acm" => state.acm_state.reset(),
            #[cfg(feature = "wafv2")]
            "wafv2" | "waf" => state.wafv2_state.reset(),
            #[cfg(feature = "organizations")]
            "organizations" => state.organizations_state.reset(),
            #[cfg(feature = "pipes")]
            "pipes" => state.pipes_state.reset(),
            #[cfg(feature = "msk")]
            "msk" | "kafka" => state.msk_state.reset(),
            #[cfg(feature = "appsync")]
            "appsync" => state.appsync_state.reset(),
            _ => {}
        }
    }

    let resp_json = json!({
        "status": "ok",
        "message": "State reset successfully",
        "reset_services": target_services,
    });

    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "application/json")
        .body(Body::from(resp_json.to_string()))
        .unwrap()
}

pub async fn state_dump_handler(
    State(state): State<AppState>,
    req: Request<Body>,
) -> Response<Body> {
    let body_bytes = match req.into_body().collect().await {
        Ok(c) => c.to_bytes(),
        Err(_) => bytes::Bytes::new(),
    };

    let dump_req: DumpStateRequest = if !body_bytes.is_empty() {
        serde_json::from_slice(&body_bytes).unwrap_or_default()
    } else {
        DumpStateRequest::default()
    };

    let snapshot = state.export_snapshot();

    if let Some(file_path) = dump_req.file_path {
        let json_str = match serde_json::to_string_pretty(&snapshot) {
            Ok(s) => s,
            Err(e) => {
                return Response::builder()
                    .status(StatusCode::INTERNAL_SERVER_ERROR)
                    .body(Body::from(e.to_string()))
                    .unwrap();
            }
        };

        if let Err(e) = std::fs::write(&file_path, json_str) {
            return Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Body::from(format!(
                    "Failed to write snapshot to {}: {}",
                    file_path, e
                )))
                .unwrap();
        }

        let resp_json = json!({
            "status": "ok",
            "message": "Snapshot saved to file",
            "file_path": file_path
        });

        Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "application/json")
            .body(Body::from(resp_json.to_string()))
            .unwrap()
    } else {
        let json_str = serde_json::to_string(&snapshot).unwrap_or_else(|_| "{}".to_string());
        Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "application/json")
            .body(Body::from(json_str))
            .unwrap()
    }
}

#[optimize(size)]
pub async fn state_load_handler(
    State(state): State<AppState>,
    req: Request<Body>,
) -> Response<Body> {
    let body_bytes = match req.into_body().collect().await {
        Ok(c) => c.to_bytes(),
        Err(e) => {
            return Response::builder()
                .status(StatusCode::BAD_REQUEST)
                .body(Body::from(e.to_string()))
                .unwrap();
        }
    };

    // Try parsing as direct RustStackStateSnapshot first, then as LoadStateRequest wrapper
    let snapshot: RustStackStateSnapshot =
        if let Ok(snap) = serde_json::from_slice::<RustStackStateSnapshot>(&body_bytes) {
            snap
        } else if let Ok(load_req) = serde_json::from_slice::<LoadStateRequest>(&body_bytes) {
            if let Some(snap) = load_req.snapshot {
                snap
            } else if let Some(file_path) = load_req.file_path {
                match std::fs::read_to_string(&file_path) {
                    Ok(content) => match serde_json::from_str(&content) {
                        Ok(snap) => snap,
                        Err(e) => {
                            return Response::builder()
                                .status(StatusCode::BAD_REQUEST)
                                .body(Body::from(format!("Invalid snapshot file format: {}", e)))
                                .unwrap();
                        }
                    },
                    Err(e) => {
                        return Response::builder()
                            .status(StatusCode::BAD_REQUEST)
                            .body(Body::from(format!(
                                "Failed to read file {}: {}",
                                file_path, e
                            )))
                            .unwrap();
                    }
                }
            } else {
                return Response::builder()
                    .status(StatusCode::BAD_REQUEST)
                    .body(Body::from("Missing snapshot or file_path in request"))
                    .unwrap();
            }
        } else {
            return Response::builder()
                .status(StatusCode::BAD_REQUEST)
                .body(Body::from("Invalid JSON snapshot payload"))
                .unwrap();
        };

    let version = snapshot.version;
    let created_at = snapshot.created_at;
    state.import_snapshot(snapshot);

    let resp_json = json!({
        "status": "ok",
        "message": "State loaded successfully",
        "snapshot_version": version,
        "created_at": created_at
    });

    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "application/json")
        .body(Body::from(resp_json.to_string()))
        .unwrap()
}
