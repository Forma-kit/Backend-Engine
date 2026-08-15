// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::{
    db::models::MountMode,
    sandbox::session::ShellSession,
};

#[tokio::test]
async fn test_sandbox_session_lifecycle() {
    let session = ShellSession::new_ephemeral("./storage_root/staging/dummy", MountMode::ReadOnly, 10).await;
    assert!(session.is_ok());

    let session = session.unwrap();
    let res = session.destroy().await;
    assert!(res.is_ok());
}
