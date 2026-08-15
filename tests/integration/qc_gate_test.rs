// SPDX-FileCopyrightText: 2026 Lukáš Havel <havel.lukas@live.com>
// SPDX-License-Identifier: AGPL-3.0-only

use backend_engine::orchestration::agents::quality_control::QualityControlAgent;

#[test]
fn test_qc_rule_violation_parsing() {
    let mock_qc_response = r#"
Analysis complete:
VIOLATION: | CIS-AWS-1.2 | Critical | Security group allows 0.0.0.0/0 on port 22 | sg.tf | Restrict SSH ingress
VIOLATION: | NIST-800-53 | Medium | S3 bucket encryption disabled | s3.tf | Enable AES-256 KMS
    "#;

    let report_id = "report-12345";
    let violations = QualityControlAgent::parse_violations(report_id, mock_qc_response);

    assert_eq!(violations.len(), 2);
    assert_eq!(violations[0].rule_id, "CIS-AWS-1.2");
    assert_eq!(violations[0].severity, "Critical");
    assert_eq!(violations[1].rule_id, "NIST-800-53");
    assert_eq!(violations[1].severity, "Medium");
}
