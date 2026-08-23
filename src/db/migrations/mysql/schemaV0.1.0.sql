-- SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
-- SPDX-License-Identifier: AGPL-3.0-only

-- Consolidated FORMA MySQL / MariaDB Schema V0.1.0

CREATE TABLE IF NOT EXISTS users (
    id VARCHAR(36) PRIMARY KEY,
    username VARCHAR(64) UNIQUE NOT NULL,
    email VARCHAR(255) UNIQUE,
    password_hash VARCHAR(255) NOT NULL,
    kek_salt VARBINARY(32) NOT NULL,
    platform_role VARCHAR(32) NOT NULL DEFAULT 'maintainer',
    is_active TINYINT(1) NOT NULL DEFAULT 1,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    last_active_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS bootstrap_keys (
    key_hash VARCHAR(64) PRIMARY KEY,
    is_claimed TINYINT(1) NOT NULL DEFAULT 0,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    claimed_by_user_id VARCHAR(36),
    FOREIGN KEY(claimed_by_user_id) REFERENCES users(id) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS project_workspaces (
    id VARCHAR(36) PRIMARY KEY,
    user_id VARCHAR(36) NOT NULL,
    owner_id VARCHAR(36),
    name VARCHAR(128) NOT NULL,
    description TEXT,
    git_repo_path VARCHAR(512),
    storage_mount_path VARCHAR(512),
    vault_path VARCHAR(512),
    dek_encrypted VARBINARY(256) NOT NULL,
    dek_nonce VARBINARY(32) NOT NULL,
    tree_manifest_enc LONGBLOB,
    tree_nonce VARBINARY(32),
    last_committed_at DATETIME(6),
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    FOREIGN KEY(owner_id) REFERENCES users(id) ON DELETE CASCADE,
    UNIQUE(user_id, name)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS project_members (
    project_id VARCHAR(36) NOT NULL,
    user_id VARCHAR(36) NOT NULL,
    project_role VARCHAR(32) NOT NULL,
    granted_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    granted_by_user_id VARCHAR(36) NOT NULL,
    PRIMARY KEY(project_id, user_id),
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    FOREIGN KEY(granted_by_user_id) REFERENCES users(id) ON DELETE RESTRICT
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS project_central_memories (
    id VARCHAR(36) PRIMARY KEY,
    project_id VARCHAR(36) UNIQUE NOT NULL,
    architecture_summary LONGTEXT,
    stack_outline_json LONGTEXT,
    config_defaults_json LONGTEXT,
    updated_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
    updated_by_user_id VARCHAR(36) NOT NULL,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE RESTRICT
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS project_documents (
    id VARCHAR(36) PRIMARY KEY,
    project_id VARCHAR(36) NOT NULL,
    title VARCHAR(255) NOT NULL,
    slug VARCHAR(128) NOT NULL,
    doc_type VARCHAR(64) NOT NULL,
    content_markdown LONGTEXT NOT NULL,
    version BIGINT NOT NULL DEFAULT 1,
    created_by_user_id VARCHAR(36) NOT NULL,
    created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
    updated_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
    updated_by_user_id VARCHAR(36) NOT NULL,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(created_by_user_id) REFERENCES users(id) ON DELETE RESTRICT,
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE RESTRICT,
    UNIQUE KEY uk_project_documents_slug (project_id, slug)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS task_chats (
    id VARCHAR(36) PRIMARY KEY,
    project_id VARCHAR(36) NOT NULL,
    created_by_user_id VARCHAR(36) NOT NULL,
    title VARCHAR(255) NOT NULL,
    objective_summary TEXT,
    status VARCHAR(32) NOT NULL DEFAULT 'active',
    log_directory VARCHAR(512) NOT NULL,
    created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
    updated_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3) ON UPDATE CURRENT_TIMESTAMP(3),
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(created_by_user_id) REFERENCES users(id) ON DELETE RESTRICT
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS chat_messages (
    id VARCHAR(36) PRIMARY KEY,
    task_id VARCHAR(36) NOT NULL,
    sender_role VARCHAR(32) NOT NULL,
    sender_id VARCHAR(64),
    content LONGTEXT NOT NULL,
    metadata_json LONGTEXT,
    sequence_number BIGINT NOT NULL,
    created_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3),
    FOREIGN KEY(task_id) REFERENCES task_chats(id) ON DELETE CASCADE,
    UNIQUE KEY uk_chat_messages_task_seq (task_id, sequence_number)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS stack_telemetry_records (
    id VARCHAR(36) PRIMARY KEY,
    stack_archetype VARCHAR(255) NOT NULL,
    component_types_json LONGTEXT NOT NULL,
    autonomy_tier INT NOT NULL,
    execution_outcome VARCHAR(32) NOT NULL,
    duration_seconds BIGINT,
    sanitized_blueprint_summary LONGTEXT,
    recorded_at DATETIME(3) NOT NULL DEFAULT CURRENT_TIMESTAMP(3)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS secret_vault_entries (
    id VARCHAR(36) PRIMARY KEY,
    user_id VARCHAR(36) NOT NULL,
    label VARCHAR(128) NOT NULL,
    secret_type VARCHAR(64) NOT NULL,
    provider_tag VARCHAR(64) NOT NULL,
    payload_encrypted LONGBLOB NOT NULL,
    payload_nonce VARBINARY(32) NOT NULL,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    last_used_at DATETIME(6),
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    UNIQUE(user_id, label)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS deployment_requests (
    id VARCHAR(36) PRIMARY KEY,
    user_id VARCHAR(36) NOT NULL,
    project_id VARCHAR(36),
    title VARCHAR(255) NOT NULL,
    user_intent_raw LONGTEXT NOT NULL,
    state VARCHAR(64) NOT NULL DEFAULT 'Discovery',
    autonomy_tier BIGINT NOT NULL DEFAULT 1,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    completed_at DATETIME(6),
    locked_by VARCHAR(64),
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS infrastructure_plans (
    id VARCHAR(36) PRIMARY KEY,
    deployment_request_id VARCHAR(36) UNIQUE NOT NULL,
    version BIGINT NOT NULL DEFAULT 1,
    opentofu_configs_path VARCHAR(512),
    ansible_playbooks_path VARCHAR(512),
    rollback_plan_path VARCHAR(512),
    test_criteria_path VARCHAR(512),
    cost_estimate_usd DOUBLE,
    compliance_state VARCHAR(64) NOT NULL DEFAULT 'Pending',
    compliance_report_id VARCHAR(36),
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    FOREIGN KEY(deployment_request_id) REFERENCES deployment_requests(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS compliance_audit_reports (
    id VARCHAR(36) PRIMARY KEY,
    plan_id VARCHAR(36) NOT NULL,
    overall_result VARCHAR(64) NOT NULL,
    evaluated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    agent_session_id VARCHAR(36),
    FOREIGN KEY(plan_id) REFERENCES infrastructure_plans(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS compliance_violations (
    id VARCHAR(36) PRIMARY KEY,
    report_id VARCHAR(36) NOT NULL,
    rule_id VARCHAR(128) NOT NULL,
    severity VARCHAR(32) NOT NULL,
    description TEXT NOT NULL,
    affected_artifact VARCHAR(512) NOT NULL,
    remediation_hint TEXT NOT NULL,
    FOREIGN KEY(report_id) REFERENCES compliance_audit_reports(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS orchestrator_sessions (
    id VARCHAR(36) PRIMARY KEY,
    user_id VARCHAR(36) NOT NULL,
    deployment_request_id VARCHAR(36),
    state_summary TEXT,
    opened_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    closed_at DATETIME(6),
    FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE,
    FOREIGN KEY(deployment_request_id) REFERENCES deployment_requests(id) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS agent_session_contexts (
    id VARCHAR(36) PRIMARY KEY,
    orchestrator_session_id VARCHAR(36) NOT NULL,
    agent_role VARCHAR(64) NOT NULL,
    inference_provider_id VARCHAR(36),
    model_id VARCHAR(128),
    system_prompt_hash VARCHAR(64) NOT NULL,
    input_payload_hash VARCHAR(64) NOT NULL,
    tokens_input BIGINT NOT NULL DEFAULT 0,
    tokens_output BIGINT NOT NULL DEFAULT 0,
    cost_usd_estimate DOUBLE NOT NULL DEFAULT 0.0,
    invoked_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    completed_at DATETIME(6),
    outcome VARCHAR(64) NOT NULL DEFAULT 'Pending',
    FOREIGN KEY(orchestrator_session_id) REFERENCES orchestrator_sessions(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS audit_diary_entries (
    id BIGINT PRIMARY KEY AUTO_INCREMENT,
    orchestrator_session_id VARCHAR(36) NOT NULL,
    entry_type VARCHAR(64) NOT NULL,
    actor VARCHAR(64) NOT NULL,
    description TEXT NOT NULL,
    payload_ref VARCHAR(512),
    recorded_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    prev_hash VARBINARY(32) NOT NULL,
    FOREIGN KEY(orchestrator_session_id) REFERENCES orchestrator_sessions(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS execution_sessions (
    id VARCHAR(36) PRIMARY KEY,
    deployment_request_id VARCHAR(36) NOT NULL,
    plan_id VARCHAR(36) NOT NULL,
    microvm_id VARCHAR(64) NOT NULL,
    preflight_passed TINYINT(1) NOT NULL DEFAULT 0,
    backup_verified TINYINT(1) NOT NULL DEFAULT 0,
    backup_snapshot_ref VARCHAR(512),
    execution_log_path VARCHAR(512),
    postflight_passed TINYINT(1) NOT NULL DEFAULT 0,
    outcome VARCHAR(64) NOT NULL DEFAULT 'Pending',
    started_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    completed_at DATETIME(6),
    FOREIGN KEY(deployment_request_id) REFERENCES deployment_requests(id) ON DELETE CASCADE,
    FOREIGN KEY(plan_id) REFERENCES infrastructure_plans(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS staging_artifact_workspaces (
    id VARCHAR(36) PRIMARY KEY,
    deployment_request_id VARCHAR(36) NOT NULL,
    host_path VARCHAR(512) NOT NULL,
    is_mounted_in_vm TINYINT(1) NOT NULL DEFAULT 0,
    mount_mode VARCHAR(32) NOT NULL DEFAULT 'ReadOnly',
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    finalized_at DATETIME(6),
    discarded_at DATETIME(6),
    FOREIGN KEY(deployment_request_id) REFERENCES deployment_requests(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS monitoring_reports (
    id VARCHAR(36) PRIMARY KEY,
    project_id VARCHAR(36) NOT NULL,
    report_type VARCHAR(64) NOT NULL,
    findings_summary TEXT NOT NULL,
    severity VARCHAR(32) NOT NULL,
    generated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    associated_plan_id VARCHAR(36),
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS cost_intelligence_records (
    id VARCHAR(36) PRIMARY KEY,
    project_id VARCHAR(36) NOT NULL,
    record_type VARCHAR(64) NOT NULL,
    description TEXT NOT NULL,
    potential_saving_usd DOUBLE NOT NULL DEFAULT 0.0,
    generated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    associated_plan_id VARCHAR(36),
    status VARCHAR(32) NOT NULL DEFAULT 'Pending',
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS global_inference_providers (
    id VARCHAR(36) PRIMARY KEY,
    provider_tag VARCHAR(64) UNIQUE NOT NULL,
    driver VARCHAR(64) NOT NULL,
    api_base_url VARCHAR(512),
    api_key_encrypted VARBINARY(256),
    api_key_nonce VARBINARY(32),
    api_version VARCHAR(64),
    default_model_id VARCHAR(128),
    is_enabled TINYINT(1) NOT NULL DEFAULT 1,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    created_by_user_id VARCHAR(36) NOT NULL,
    FOREIGN KEY(created_by_user_id) REFERENCES users(id) ON DELETE RESTRICT
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS project_inference_overrides (
    id VARCHAR(36) PRIMARY KEY,
    project_id VARCHAR(36) NOT NULL,
    agent_role VARCHAR(64),
    provider_tag VARCHAR(64) NOT NULL,
    api_base_url VARCHAR(512),
    api_key_encrypted VARBINARY(256),
    api_key_nonce VARBINARY(32),
    model_id VARCHAR(128),
    temperature DOUBLE,
    created_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6),
    updated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    updated_by_user_id VARCHAR(36) NOT NULL,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE RESTRICT,
    UNIQUE KEY uk_proj_agent (project_id, agent_role)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS agent_prompt_customizations (
    id VARCHAR(36) PRIMARY KEY,
    project_id VARCHAR(36) NOT NULL,
    agent_role VARCHAR(64) NOT NULL,
    custom_prompt LONGTEXT NOT NULL,
    is_active TINYINT(1) NOT NULL DEFAULT 1,
    updated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    updated_by_user_id VARCHAR(36) NOT NULL,
    FOREIGN KEY(project_id) REFERENCES project_workspaces(id) ON DELETE CASCADE,
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE RESTRICT,
    UNIQUE KEY uk_proj_agent_prompt (project_id, agent_role)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE TABLE IF NOT EXISTS runtime_engine_settings (
    setting_key VARCHAR(128) PRIMARY KEY,
    setting_value TEXT NOT NULL,
    updated_at DATETIME(6) NOT NULL DEFAULT CURRENT_TIMESTAMP(6) ON UPDATE CURRENT_TIMESTAMP(6),
    updated_by_user_id VARCHAR(36),
    FOREIGN KEY(updated_by_user_id) REFERENCES users(id) ON DELETE SET NULL
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;

CREATE INDEX idx_task_chats_project_id ON task_chats(project_id);
CREATE INDEX idx_chat_messages_task_id_seq ON chat_messages(task_id, sequence_number);
CREATE INDEX idx_project_documents_project_id ON project_documents(project_id);
