// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::db::models::DeploymentState;

#[test]
fn test_fsm_valid_transitions() {
    let state = DeploymentState::Discovery;
    assert!(state.try_transition(DeploymentState::Designing).is_ok());

    let state = DeploymentState::Designing;
    assert!(state.try_transition(DeploymentState::Auditing).is_ok());
    assert!(state.try_transition(DeploymentState::PendingApproval).is_ok());

    let state = DeploymentState::PendingApproval;
    assert!(state.try_transition(DeploymentState::Executing).is_ok());
    assert!(state.try_transition(DeploymentState::Rejected).is_ok());

    let state = DeploymentState::Executing;
    assert!(state.try_transition(DeploymentState::Verifying).is_ok());
    assert!(state.try_transition(DeploymentState::RolledBack).is_ok());

    let state = DeploymentState::Verifying;
    assert!(state.try_transition(DeploymentState::Committed).is_ok());

    let state = DeploymentState::Committed;
    assert!(state.try_transition(DeploymentState::Completed).is_ok());
}

#[test]
fn test_fsm_invalid_transitions() {
    let state = DeploymentState::Discovery;
    // Cannot jump directly from Discovery to Executing or Committed
    assert!(state.try_transition(DeploymentState::Executing).is_err());
    assert!(state.try_transition(DeploymentState::Committed).is_err());

    let state = DeploymentState::Completed;
    assert!(state.try_transition(DeploymentState::Executing).is_err());
}
