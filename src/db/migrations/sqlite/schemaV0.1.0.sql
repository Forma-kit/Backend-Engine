-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
-- SPDX-License-Identifier: AGPL-3.0-only

-- Consolidated FORMA SQLite Schema V0.1.0

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    username TEXT UNIQUE NOT NULL,
    email TEXT,
    password_hash TEXT NOT NULL,
    kek_salt BLOB NOT NULL,
    platform_role TEXT NOT NULL DEFAULT 'maintainer',
    is_active BOOLEAN NOT NULL DEFAULT 1,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_active_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS bootstrap_keys (
    key_hash TEXT PRIMARY KEY,
    is_claimed BOOLEAN NOT NULL DEFAULT 0,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    claimed_by_user_id TEXT,
    FOREIGN KEY(claimed_by_user_id) REFERENCES users(id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS project_workspaces (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    owner_id TEXT REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT,
    git_repo_path TEXT,
    storage_mount_path TEXT,
    vault_path TEXT,
    dek_encrypted BLOB NOT NULL,
    dek_nonce BLOB NOT NULL,
    tree_manifest_enc BLOB,
    tree_nonce BLOB,
    last_committed_at DATETIME,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    UNIQUE(user_id, name)
);

CREATE TABLE IF NOT EXISTS project_members (
    project_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    project_role TEXT NOT NULL,
    granted_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    granted_by_user_id TEXT NOT NULL,
    PRIMARY KEY(project_id, user_id),
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    FOREIGN KEY(granted_by_user_id) REFERENCES users(id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS project_central_memories (
    id TEXT PRIMARY KEY,
    project_id TEXT UNIQUE NOT NULL,
    architecture_summary TEXT,
    stack_outline_json TEXT,
    config_defaults_json TEXT,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by_user_id TEXT NOT NULL,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS project_documents (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    title TEXT NOT NULL,
    slug TEXT NOT NULL,
    doc_type TEXT NOT NULL,
    content_markdown TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    created_by_user_id TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by_user_id TEXT NOT NULL,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(created_by_user_id) REFERENCES users(id) ON DELETE RESTRICT,
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE RESTRICT,
    UNIQUE(project_id, slug)
);

CREATE TABLE IF NOT EXISTS task_chats (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    created_by_user_id TEXT NOT NULL,
    title TEXT NOT NULL,
    objective_summary TEXT,
    status TEXT NOT NULL DEFAULT 'active',
    log_directory TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(created_by_user_id) REFERENCES users(id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS chat_messages (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    sender_role TEXT NOT NULL,
    sender_id TEXT,
    content TEXT NOT NULL,
    metadata_json TEXT,
    sequence_number INTEGER NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(task_id) REFERENCES task_chats(id) ON DELETE CASCADE,
    UNIQUE(task_id, sequence_number)
);

CREATE TABLE IF NOT EXISTS stack_telemetry_records (
    id TEXT PRIMARY KEY,
    stack_archetype TEXT NOT NULL,
    component_types_json TEXT NOT NULL,
    autonomy_tier INTEGER NOT NULL,
    execution_outcome TEXT NOT NULL,
    duration_seconds INTEGER,
    sanitized_blueprint_summary TEXT,
    recorded_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS secret_vault_entries (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    label TEXT NOT NULL,
    secret_type TEXT NOT NULL,
    provider_tag TEXT NOT NULL,
    payload_encrypted BLOB NOT NULL,
    payload_nonce BLOB NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    last_used_at DATETIME,
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    UNIQUE(user_id, label)
);

CREATE TABLE IF NOT EXISTS deployment_requests (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    project_id TEXT,
    title TEXT NOT NULL,
    user_intent_raw TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'Discovery',
    autonomy_tier INTEGER NOT NULL DEFAULT 1,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    completed_at DATETIME,
    locked_by TEXT,
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS infrastructure_plans (
    id TEXT PRIMARY KEY,
    deployment_request_id TEXT UNIQUE NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    opentofu_configs_path TEXT,
    ansible_playbooks_path TEXT,
    rollback_plan_path TEXT,
    test_criteria_path TEXT,
    cost_estimate_usd REAL,
    compliance_state TEXT NOT NULL DEFAULT 'Pending',
    compliance_report_id TEXT,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(deployment_request_id) REFERENCES deployment_requests(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS compliance_audit_reports (
    id TEXT PRIMARY KEY,
    plan_id TEXT NOT NULL,
    overall_result TEXT NOT NULL,
    evaluated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    agent_session_id TEXT,
    FOREIGN KEY(plan_id) REFERENCES infrastructure_plans(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS compliance_violations (
    id TEXT PRIMARY KEY,
    report_id TEXT NOT NULL,
    rule_id TEXT NOT NULL,
    severity TEXT NOT NULL,
    description TEXT NOT NULL,
    affected_artifact TEXT NOT NULL,
    remediation_hint TEXT NOT NULL,
    FOREIGN KEY(report_id) REFERENCES compliance_audit_reports(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS orchestrator_sessions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    deployment_request_id TEXT,
    state_summary TEXT,
    opened_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    closed_at DATETIME,
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    FOREIGN KEY(deployment_request_id) REFERENCES deployment_requests(id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS agent_session_contexts (
    id TEXT PRIMARY KEY,
    orchestrator_session_id TEXT NOT NULL,
    agent_role TEXT NOT NULL,
    inference_provider_id TEXT,
    model_id TEXT,
    system_prompt_hash TEXT NOT NULL,
    input_payload_hash TEXT NOT NULL,
    tokens_input INTEGER NOT NULL DEFAULT 0,
    tokens_output INTEGER NOT NULL DEFAULT 0,
    cost_usd_estimate REAL NOT NULL DEFAULT 0.0,
    invoked_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    completed_at DATETIME,
    outcome TEXT NOT NULL DEFAULT 'Pending',
    FOREIGN KEY(orchestrator_session_id) REFERENCES orchestrator_sessions(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS audit_diary_entries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    orchestrator_session_id TEXT NOT NULL,
    entry_type TEXT NOT NULL,
    actor TEXT NOT NULL,
    description TEXT NOT NULL,
    payload_ref TEXT,
    recorded_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    prev_hash BLOB NOT NULL,
    FOREIGN KEY(orchestrator_session_id) REFERENCES orchestrator_sessions(id) ON DELETE CASCADE
);

CREATE TRIGGER IF NOT EXISTS audit_diary_no_update
BEFORE UPDATE ON audit_diary_entries
BEGIN
    SELECT RAISE(FAIL, 'Audit diary entries are immutable and cannot be updated');
END;

CREATE TRIGGER IF NOT EXISTS audit_diary_no_delete
BEFORE DELETE ON audit_diary_entries
BEGIN
    SELECT RAISE(FAIL, 'Audit diary entries are immutable and cannot be deleted');
END;

CREATE TABLE IF NOT EXISTS execution_sessions (
    id TEXT PRIMARY KEY,
    deployment_request_id TEXT NOT NULL,
    plan_id TEXT NOT NULL,
    microvm_id TEXT NOT NULL,
    preflight_passed BOOLEAN NOT NULL DEFAULT 0,
    backup_verified BOOLEAN NOT NULL DEFAULT 0,
    backup_snapshot_ref TEXT,
    execution_log_path TEXT,
    postflight_passed BOOLEAN NOT NULL DEFAULT 0,
    outcome TEXT NOT NULL DEFAULT 'Pending',
    started_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    completed_at DATETIME,
    FOREIGN KEY(deployment_request_id) REFERENCES deployment_requests(id) ON DELETE CASCADE,
    FOREIGN KEY(plan_id) REFERENCES infrastructure_plans(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS staging_artifact_workspaces (
    id TEXT PRIMARY KEY,
    deployment_request_id TEXT NOT NULL,
    host_path TEXT NOT NULL,
    is_mounted_in_vm BOOLEAN NOT NULL DEFAULT 0,
    mount_mode TEXT NOT NULL DEFAULT 'ReadOnly',
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    finalized_at DATETIME,
    discarded_at DATETIME,
    FOREIGN KEY(deployment_request_id) REFERENCES deployment_requests(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS monitoring_reports (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    report_type TEXT NOT NULL,
    findings_summary TEXT NOT NULL,
    severity TEXT NOT NULL,
    generated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    associated_plan_id TEXT,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS cost_intelligence_records (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    record_type TEXT NOT NULL,
    description TEXT NOT NULL,
    potential_saving_usd REAL NOT NULL DEFAULT 0.0,
    generated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    associated_plan_id TEXT,
    status TEXT NOT NULL DEFAULT 'Pending',
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS global_inference_providers (
    id TEXT PRIMARY KEY,
    provider_tag TEXT UNIQUE NOT NULL,
    driver TEXT NOT NULL,
    api_base_url TEXT,
    api_key_encrypted BLOB,
    api_key_nonce BLOB,
    api_version TEXT,
    default_model_id TEXT,
    is_enabled BOOLEAN NOT NULL DEFAULT 1,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    created_by_user_id TEXT NOT NULL,
    FOREIGN KEY(created_by_user_id) REFERENCES users(id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS project_inference_overrides (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    agent_role TEXT,
    provider_tag TEXT NOT NULL,
    api_base_url TEXT,
    api_key_encrypted BLOB,
    api_key_nonce BLOB,
    model_id TEXT,
    temperature REAL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by_user_id TEXT NOT NULL,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE RESTRICT,
    UNIQUE(project_id, agent_role)
);

CREATE TABLE IF NOT EXISTS agent_prompt_customizations (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    agent_role TEXT NOT NULL,
    custom_prompt TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT 1,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by_user_id TEXT NOT NULL,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE RESTRICT,
    UNIQUE(project_id, agent_role)
);

CREATE TABLE IF NOT EXISTS runtime_engine_settings (
    setting_key TEXT PRIMARY KEY,
    setting_value TEXT NOT NULL,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_by_user_id TEXT,
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_task_chats_project_id ON task_chats(project_id);
CREATE INDEX IF NOT EXISTS idx_chat_messages_task_id_seq ON chat_messages(task_id, sequence_number);
CREATE INDEX IF NOT EXISTS idx_project_documents_project_id ON project_documents(project_id);
