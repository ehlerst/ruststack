use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use ruststack_server::{create_router, AppState};
use tower::ServiceExt;

#[tokio::test]
async fn test_server_unified_routing() {
    let state = AppState::new("us-east-1".to_string(), "000000000000".to_string());
    let app = create_router(state);

    // 1. Health check (always enabled regardless of service features)
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/_ruststack/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = resp.into_body().collect().await.unwrap().to_bytes();
    assert!(body.as_ref().starts_with(b"{\"status\": \"running\""));

    // 2. S3 create bucket via unified router
    #[cfg(feature = "s3")]
    {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri("/unified-bucket")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }

    // Verify disabled service returns 501 Not Implemented when compiled without it
    #[cfg(not(feature = "sqs"))]
    {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "AmazonSQS.CreateQueue")
                    .header("content-type", "application/x-amz-json-1.0")
                    .body(Body::from(r#"{"QueueName": "disabled-queue"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_IMPLEMENTED);
    }

    #[cfg(all(
        feature = "sqs",
        feature = "sns",
        feature = "events",
        feature = "ssm",
        feature = "secretsmanager",
        feature = "sts",
        feature = "dynamodb",
        feature = "kms",
        feature = "logs",
        feature = "iam",
        feature = "cloudwatch",
        feature = "ses",
        feature = "kinesis",
        feature = "lambda",
        feature = "cognito",
        feature = "apigateway",
        feature = "route53",
        feature = "stepfunctions",
        feature = "cloudformation",
        feature = "ecr",
        feature = "ecs",
        feature = "ec2",
        feature = "elbv2",
        feature = "bedrock",
        feature = "opensearch",
        feature = "athena",
        feature = "rds",
        feature = "elasticache",
        feature = "redshift",
        feature = "acm",
        feature = "wafv2",
        feature = "organizations",
        feature = "pipes",
        feature = "msk",
        feature = "appsync",
    ))]
    {
        // 3. SQS create queue via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "AmazonSQS.CreateQueue")
                    .header("content-type", "application/x-amz-json-1.0")
                    .body(Body::from(r#"{"QueueName": "unified-queue"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 4. SNS create topic via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "AmazonSNS.CreateTopic")
                    .header("content-type", "application/x-amz-json-1.0")
                    .body(Body::from(r#"{"Name": "unified-topic"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 5. EventBridge PutEvents via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "AWSEvents.PutEvents")
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        serde_json::json!({
                            "Entries": [
                                {
                                    "Source": "unified.test",
                                    "DetailType": "HealthEvent",
                                    "Detail": "{\"status\": \"ok\"}"
                                }
                            ]
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 6. SSM PutParameter via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "AmazonSSM.PutParameter")
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        serde_json::json!({
                            "Name": "/test/key",
                            "Value": "val123",
                            "Type": "String"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 7. SecretsManager CreateSecret via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "secretsmanager.CreateSecret")
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        serde_json::json!({
                            "Name": "test-secret",
                            "SecretString": "sec123"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 8. STS GetCallerIdentity via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header(
                        "x-amz-target",
                        "AWSSecurityTokenServiceV20110615.GetCallerIdentity",
                    )
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(r#"{}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 9. DynamoDB CreateTable via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "DynamoDB_20120810.CreateTable")
                    .header("content-type", "application/x-amz-json-1.0")
                    .body(Body::from(
                        serde_json::json!({
                            "TableName": "UnifiedTable",
                            "KeySchema": [
                                { "AttributeName": "pk", "KeyType": "HASH" }
                            ],
                            "AttributeDefinitions": [
                                { "AttributeName": "pk", "AttributeType": "S" }
                            ],
                            "BillingMode": "PAY_PER_REQUEST"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            val["TableDescription"]["TableStatus"].as_str().unwrap(),
            "ACTIVE"
        );

        // 10. KMS CreateKey via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "TrentService.CreateKey")
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(r#"{"Description": "unified-kms-key"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 11. CloudWatch Logs CreateLogGroup via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "Logs_20140328.CreateLogGroup")
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(r#"{"logGroupName": "/aws/lambda/unified-log"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 12. IAM CreateRole via unified router (Query protocol)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from(
                        "Action=CreateRole&RoleName=UnifiedRole&AssumeRolePolicyDocument=%7B%7D",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 13. CloudWatch PutMetricData via unified router
        let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from("Action=PutMetricData&Namespace=System&MetricData.member.1.MetricName=CPUUtilization&MetricData.member.1.Value=12.5"))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 14. SES VerifyEmailIdentity via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from(
                        "Action=VerifyEmailIdentity&EmailAddress=admin@example.com",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 15. Kinesis CreateStream via unified router
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "Kinesis_20131202.CreateStream")
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        r#"{"StreamName": "unified-stream", "ShardCount": 1}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 16. Lambda CreateFunction via unified router (REST JSON)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/2015-03-31/functions")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "FunctionName": "unified-func",
                            "Runtime": "python3.11",
                            "Role": "arn:aws:iam::000000000000:role/service-role",
                            "Handler": "index.handler"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);

        // 17. Cognito CreateUserPool via unified router (JSON target)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header(
                        "x-amz-target",
                        "AWSCognitoIdentityProviderService.CreateUserPool",
                    )
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        serde_json::json!({
                            "PoolName": "unified-pool"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 18. API Gateway CreateRestApi via unified router (REST JSON)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/restapis")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "name": "unified-api"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);

        // 19. Route53 CreateHostedZone via unified router (REST JSON)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/2013-04-01/hostedzone")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "Name": "example.internal.",
                            "CallerReference": "ref-unified-123"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);

        // 20. StepFunctions CreateStateMachine via unified router (JSON 1.0 target)
        let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/")
                .header("x-amz-target", "AWSStepFunctions.CreateStateMachine")
                .header("content-type", "application/x-amz-json-1.0")
                .body(Body::from(
                    serde_json::json!({
                        "Name": "unified-state-machine",
                        "Definition": "{\"StartAt\":\"PassState\",\"States\":{\"PassState\":{\"Type\":\"Pass\",\"End\":true}}}",
                        "RoleArn": "arn:aws:iam::000000000000:role/SFNRole"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 21. CloudFormation CreateStack via unified router (Query Protocol)
        let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(
                    "Action=CreateStack&StackName=unified-stack&TemplateBody=%7B%22Resources%22%3A%7B%7D%7D",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 22. ECR CreateRepository via unified router (JSON 1.1 target)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header(
                        "x-amz-target",
                        "AmazonEC2ContainerRegistry_V20150921.CreateRepository",
                    )
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        serde_json::json!({
                            "repositoryName": "unified-repo"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 23. ECS CreateCluster via unified router (JSON 1.1 target)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header(
                        "x-amz-target",
                        "AmazonEC2ContainerServiceV20141113.CreateCluster",
                    )
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        serde_json::json!({
                            "clusterName": "unified-ecs-cluster"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 24. EC2 CreateVpc via unified router (Query Protocol)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from("Action=CreateVpc&CidrBlock=192.168.0.0/16"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 25. ELBv2 CreateTargetGroup via unified router (Query Protocol)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("content-type", "application/x-www-form-urlencoded")
                    .body(Body::from(
                        "Action=CreateTargetGroup&Name=unified-tg&Protocol=HTTP&Port=8080",
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 26. Bedrock ListFoundationModels via unified router (REST)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/foundation-models")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 27. OpenSearch CreateDomain via unified router (REST)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/2021-01-01/opensearch/domain")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "DomainName": "unified-domain"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 28. Athena StartQueryExecution via unified router (JSON 1.1)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "AmazonAthena.StartQueryExecution")
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        serde_json::json!({
                            "QueryString": "SELECT 1"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 29. RDS CreateDBInstance via unified router (Query Protocol)
        let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(
                    "Action=CreateDBInstance&DBInstanceIdentifier=router-db&Engine=postgres&DBInstanceClass=db.t3.micro&MasterUsername=root",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 30. ElastiCache CreateCacheCluster via unified router (Query Protocol)
        let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(
                    "Action=CreateCacheCluster&CacheClusterIdentifier=router-cache&Engine=redis",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 31. Redshift CreateCluster via unified router (Query Protocol)
        let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(
                    "Action=CreateCluster&ClusterIdentifier=router-redshift&NodeType=dc2.large&MasterUsername=admin&DBName=analytics",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 32. ACM RequestCertificate via unified router (JSON 1.1)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "CertificateManager.RequestCertificate")
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        serde_json::json!({
                            "DomainName": "unified.example.com",
                            "ValidationMethod": "DNS"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 33. WAFv2 CreateWebACL via unified router (JSON 1.1)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header("x-amz-target", "AWSWAF_20190729.CreateWebACL")
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from(
                        serde_json::json!({
                            "Name": "router-waf",
                            "Scope": "REGIONAL",
                            "DefaultAction": { "Allow": {} },
                            "VisibilityConfig": {
                                "SampledRequestsEnabled": true,
                                "CloudWatchMetricsEnabled": true,
                                "MetricName": "RouterWafMetric"
                            }
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 34. Organizations CreateOrganization via unified router (JSON 1.1)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/")
                    .header(
                        "x-amz-target",
                        "AWSOrganizationsV20161128.CreateOrganization",
                    )
                    .header("content-type", "application/x-amz-json-1.1")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 35. Pipes CreatePipe via unified router (REST /v1/pipes/{name})
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/pipes/unified-pipe")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "Source": "arn:aws:sqs:us-east-1:000000000000:my-queue",
                            "Target": "arn:aws:sns:us-east-1:000000000000:my-topic"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 36. MSK CreateCluster via unified router (REST /v1/clusters)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/clusters")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "ClusterName": "unified-kafka",
                            "NumberOfBrokerNodes": 3
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        // 37. AppSync CreateGraphqlApi via unified router (REST /v1/apis)
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/v1/apis")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "name": "unified-appsync",
                            "authenticationType": "API_KEY"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
}
