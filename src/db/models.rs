// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

//! SQLx models and domain entities for FORMA database tables.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum SecretType {
    ApiKey,
    SshPrivateKey,
    SshCertificate,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum MountMode {
    ReadOnly,
    ReadWrite,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, sqlx::Type, PartialEq, Eq, Hash)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum AgentRole {
    Orchestrator,
    CustomerComm,
    Design,
    QualityControl,
    Execution,
    Monitoring,
    CostIntelligence,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum AgentOutcome {
    Pending,
    Success,
    Error,
    ContextOverflow,
    ProviderError,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum AuditEntryType {
    StateTransition,
    AgentDispatch,
    AgentResponse,
    UserDecision,
    ExecutionEvent,
    SecurityEvent,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum DeploymentState {
    Discovery,
    Designing,
    Auditing,
    PendingApproval,
    Rejected,
    Executing,
    Verifying,
    Committed,
    Completed,
    RolledBack,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum ComplianceState {
    Pending,
    Approved,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum ComplianceResult {
    Approved,
    Rejected,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum ViolationSeverity {
    Critical,
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum ExecutionOutcome {
    Pending,
    Success,
    Failed,
    RolledBack,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum ReportType {
    DriftDetection,
    BackupVerification,
    HealthCheck,
    ScopeCrawlDetection,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum ReportSeverity {
    Informational,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum CostRecordType {
    BaselineComparison,
    IdleResourceAlert,
    ResizingSuggestion,
    ProviderDealAlert,
    TokenBurnReport,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum CostRecordStatus {
    Pending,
    ApprovedByUser,
    Dismissed,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum PlatformRole {
    Admin,
    Maintainer,
    Guest,
}

impl std::fmt::Display for PlatformRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlatformRole::Admin => write!(f, "admin"),
            PlatformRole::Maintainer => write!(f, "maintainer"),
            PlatformRole::Guest => write!(f, "guest"),
        }
    }
}

impl std::str::FromStr for PlatformRole {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "admin" => Ok(PlatformRole::Admin),
            "maintainer" => Ok(PlatformRole::Maintainer),
            "guest" => Ok(PlatformRole::Guest),
            other => Err(format!("Invalid platform role: {other}")),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, sqlx::Type, PartialEq, Eq)]
#[sqlx(type_name = "TEXT", rename_all = "snake_case")]
pub enum ProjectRole {
    Owner,
    Maintainer,
    Guest,
}

impl std::fmt::Display for ProjectRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectRole::Owner => write!(f, "owner"),
            ProjectRole::Maintainer => write!(f, "maintainer"),
            ProjectRole::Guest => write!(f, "guest"),
        }
    }
}

impl std::str::FromStr for ProjectRole {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "owner" => Ok(ProjectRole::Owner),
            "maintainer" => Ok(ProjectRole::Maintainer),
            "guest" => Ok(ProjectRole::Guest),
            other => Err(format!("Invalid project role: {other}")),
        }
    }
}

// ==================== Entity Models ====================

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct User {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub password_hash: String,
    pub kek_salt: Vec<u8>,
    pub platform_role: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub last_active_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPublic {
    pub id: String,
    pub username: String,
    pub email: Option<String>,
    pub platform_role: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
}

impl From<User> for UserPublic {
    fn from(u: User) -> Self {
        Self {
            id: u.id,
            username: u.username,
            email: u.email,
            platform_role: u.platform_role,
            is_active: u.is_active,
            created_at: u.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct BootstrapKey {
    pub key_hash: String,
    pub is_claimed: bool,
    pub created_at: DateTime<Utc>,
    pub claimed_by_user_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ProjectMember {
    pub project_id: String,
    pub user_id: String,
    pub project_role: String,
    pub granted_at: DateTime<Utc>,
    pub granted_by_user_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ProjectWorkspace {
    pub id: String,
    pub user_id: String,
    pub owner_id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub git_repo_path: Option<String>,
    pub storage_mount_path: Option<String>,
    pub vault_path: Option<String>,
    pub dek_encrypted: Vec<u8>,
    pub dek_nonce: Vec<u8>,
    pub tree_manifest_enc: Option<Vec<u8>>,
    pub tree_nonce: Option<Vec<u8>>,
    pub last_committed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectWithRole {
    pub id: String,
    pub owner_id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub git_repo_path: Option<String>,
    pub storage_mount_path: Option<String>,
    pub my_role: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMemberDetail {
    pub user_id: String,
    pub username: String,
    pub project_role: String,
    pub granted_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectDetail {
    pub id: String,
    pub owner_id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub git_repo_path: Option<String>,
    pub storage_mount_path: Option<String>,
    pub my_role: String,
    pub members: Vec<ProjectMemberDetail>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct SecretVaultEntry {
    pub id: String,
    pub user_id: String,
    pub label: String,
    pub secret_type: String,
    pub provider_tag: String,
    pub payload_encrypted: Vec<u8>,
    pub payload_nonce: Vec<u8>,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct DeploymentRequest {
    pub id: String,
    pub user_id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub user_intent_raw: String,
    pub state: String,
    pub autonomy_tier: i64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub locked_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct InfrastructurePlan {
    pub id: String,
    pub deployment_request_id: String,
    pub version: i64,
    pub opentofu_configs_path: Option<String>,
    pub ansible_playbooks_path: Option<String>,
    pub rollback_plan_path: Option<String>,
    pub test_criteria_path: Option<String>,
    pub cost_estimate_usd: Option<f64>,
    pub compliance_state: String,
    pub compliance_report_id: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ComplianceAuditReport {
    pub id: String,
    pub plan_id: String,
    pub overall_result: String,
    pub evaluated_at: DateTime<Utc>,
    pub agent_session_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ComplianceViolation {
    pub id: String,
    pub report_id: String,
    pub rule_id: String,
    pub severity: String,
    pub description: String,
    pub affected_artifact: String,
    pub remediation_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct OrchestratorSession {
    pub id: String,
    pub user_id: String,
    pub deployment_request_id: Option<String>,
    pub state_summary: Option<String>,
    pub opened_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AgentSessionContext {
    pub id: String,
    pub orchestrator_session_id: String,
    pub agent_role: String,
    pub inference_provider_id: Option<String>,
    pub model_id: Option<String>,
    pub system_prompt_hash: String,
    pub input_payload_hash: String,
    pub tokens_input: i64,
    pub tokens_output: i64,
    pub cost_usd_estimate: f64,
    pub invoked_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub outcome: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AuditDiaryEntry {
    pub id: i64,
    pub orchestrator_session_id: String,
    pub entry_type: String,
    pub actor: String,
    pub description: String,
    pub payload_ref: Option<String>,
    pub recorded_at: DateTime<Utc>,
    pub prev_hash: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ExecutionSession {
    pub id: String,
    pub deployment_request_id: String,
    pub plan_id: String,
    pub microvm_id: String,
    pub preflight_passed: bool,
    pub backup_verified: bool,
    pub backup_snapshot_ref: Option<String>,
    pub execution_log_path: Option<String>,
    pub postflight_passed: bool,
    pub outcome: String,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct StagingArtifactWorkspace {
    pub id: String,
    pub deployment_request_id: String,
    pub host_path: String,
    pub is_mounted_in_vm: bool,
    pub mount_mode: String,
    pub created_at: DateTime<Utc>,
    pub finalized_at: Option<DateTime<Utc>>,
    pub discarded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct MonitoringReport {
    pub id: String,
    pub project_id: String,
    pub report_type: String,
    pub findings_summary: String,
    pub severity: String,
    pub generated_at: DateTime<Utc>,
    pub associated_plan_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct CostIntelligenceRecord {
    pub id: String,
    pub project_id: String,
    pub record_type: String,
    pub description: String,
    pub potential_saving_usd: f64,
    pub generated_at: DateTime<Utc>,
    pub associated_plan_id: Option<String>,
    pub status: String,
}

/// Platform-wide inference provider database representation.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct GlobalInferenceProvider {
    pub id: String,
    pub provider_tag: String,
    pub driver: String,
    pub api_base_url: Option<String>,
    pub api_key_encrypted: Option<Vec<u8>>,
    pub api_key_nonce: Option<Vec<u8>>,
    pub api_version: Option<String>,
    pub default_model_id: Option<String>,
    pub is_enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub created_by_user_id: String,
}

/// Public DTO for global inference provider with masked API key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalInferenceProviderPublic {
    pub id: String,
    pub provider_tag: String,
    pub driver: String,
    pub api_base_url: Option<String>,
    pub api_key_preview: Option<String>,
    pub api_version: Option<String>,
    pub default_model_id: Option<String>,
    pub is_enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Project-level or per-agent-role inference configuration override.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ProjectInferenceOverride {
    pub id: String,
    pub project_id: String,
    pub agent_role: Option<String>,
    pub provider_tag: String,
    pub api_base_url: Option<String>,
    pub api_key_encrypted: Option<Vec<u8>>,
    pub api_key_nonce: Option<Vec<u8>>,
    pub model_id: Option<String>,
    pub temperature: Option<f64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub updated_by_user_id: String,
}

/// Public DTO for project inference override with masked API key preview.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInferenceOverridePublic {
    pub id: String,
    pub project_id: String,
    pub agent_role: Option<String>,
    pub provider_tag: String,
    pub api_base_url: Option<String>,
    pub api_key_preview: Option<String>,
    pub model_id: Option<String>,
    pub temperature: Option<f64>,
    pub updated_at: DateTime<Utc>,
}

/// Project-specific agent system prompt customization.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct AgentPromptCustomization {
    pub id: String,
    pub project_id: String,
    pub agent_role: String,
    pub custom_prompt: String,
    pub is_active: bool,
    pub updated_at: DateTime<Utc>,
    pub updated_by_user_id: String,
}

/// Effective configuration summary for an agent role.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentEffectiveConfig {
    pub agent_role: String,
    pub model_id: Option<String>,
    pub provider_tag: Option<String>,
    pub temperature: Option<f64>,
    pub prompt_source: String,
    pub custom_prompt_preview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_prompt: Option<String>,
    pub is_active: bool,
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_by: Option<String>,
}

/// Persisted key-value runtime engine setting.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct RuntimeEngineSetting {
    pub setting_key: String,
    pub setting_value: String,
    pub updated_at: DateTime<Utc>,
    pub updated_by_user_id: Option<String>,
}

/// Constants for supported runtime setting keys.
pub mod runtime_setting_keys {
    pub const SERVER_CORS_ALLOWED_ORIGINS: &str = "server.cors_allowed_origins";
    pub const MICROVM_DEFAULT_TIMEOUT_SECS: &str = "microvm.default_timeout_secs";
    pub const STORAGE_ROOT_DIR: &str = "storage.root_dir";
    pub const LOGGING_LEVEL: &str = "logging.level";
}

/// Masks an API key for safe public DTO transmission, displaying only the last 4 characters.
///
/// # Examples
/// ```
/// use backend_engine::db::models::mask_api_key;
/// assert_eq!(mask_api_key("sk-ant-api03-123456789Ab3X"), "sk-...Ab3X");
/// assert_eq!(mask_api_key(""), "");
/// ```
pub fn mask_api_key(key: &str) -> String {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let suffix = if trimmed.len() <= 4 {
        trimmed
    } else {
        &trimmed[trimmed.len() - 4..]
    };
    format!("sk-...{suffix}")
}

/// Project central memory hub for shared architecture, stack, and config knowledge.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ProjectCentralMemory {
    pub id: String,
    pub project_id: String,
    pub architecture_summary: Option<String>,
    pub stack_outline_json: Option<String>,
    pub config_defaults_json: Option<String>,
    pub updated_at: DateTime<Utc>,
    pub updated_by_user_id: String,
}

/// Individual document in a project's central memory.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ProjectDocument {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub slug: String,
    pub doc_type: String,
    pub content_markdown: String,
    pub version: i64,
    pub created_by_user_id: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub updated_by_user_id: String,
}

/// Summary listing DTO for project documents (omits raw content_markdown).
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ProjectDocumentSummary {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub slug: String,
    pub doc_type: String,
    pub version: i64,
    pub updated_at: DateTime<Utc>,
    pub updated_by_user_id: String,
}

/// Isolated task execution and conversational thread context.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct TaskChat {
    pub id: String,
    pub project_id: String,
    pub created_by_user_id: String,
    pub title: String,
    pub objective_summary: Option<String>,
    pub status: String,
    pub log_directory: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Individual message or agent event in a task chat thread.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ChatMessage {
    pub id: String,
    pub task_id: String,
    pub sender_role: String,
    pub sender_id: Option<String>,
    pub content: String,
    pub metadata_json: Option<String>,
    pub sequence_number: i64,
    pub created_at: DateTime<Utc>,
}

/// Anonymized telemetry record for architectural patterns and execution metrics.
#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct StackTelemetryRecord {
    pub id: String,
    pub stack_archetype: String,
    pub component_types_json: String,
    pub autonomy_tier: i32,
    pub execution_outcome: String,
    pub duration_seconds: Option<i64>,
    pub sanitized_blueprint_summary: Option<String>,
    pub recorded_at: DateTime<Utc>,
}

