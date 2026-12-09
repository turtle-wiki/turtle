//! PDF Export, tested from the outside: the real server typesets each PDF
//! in a process of its own, `turtle typeset`, and hands back what it made.
#![cfg(unix)]

mod support;

use base64::Engine;
use serde_json::json;
use support::TestServer;

#[tokio::test]
async fn a_pdf_is_typeset_in_a_process_of_its_own_and_comes_back_whole() {
    let mut server = TestServer::start().await;
    let ada = server.sign_up().await;
    let area = ada.call("create_area", json!({ "name": "Engineering" })).await["id"].clone();
    let page = ada.call("create_page", json!({ "area_id": area, "title": "Runbook" })).await["id"].clone();
    ada.call("replace_page", json!({ "page_id": page, "markdown": "## Restarting\n\nRestart the server.\n" })).await;

    let exported = ada.call("export_pdf", json!({ "area_id": area })).await;

    let pdf = base64::engine::general_purpose::STANDARD.decode(exported["content"].as_str().unwrap()).unwrap();
    assert!(pdf.starts_with(b"%PDF-"), "{:?}", String::from_utf8_lossy(&pdf[..pdf.len().min(40)]));
    assert!(pdf.trim_ascii_end().ends_with(b"%%EOF"));
    let text = pdf_extract::extract_text_from_mem(&pdf).unwrap();
    assert!(text.contains("Restart the server."), "{text}");
    server.stop().await;
}

#[tokio::test]
async fn two_pdfs_asked_for_at_once_both_come_back() {
    let mut server = TestServer::start().await;
    let ada = server.sign_up().await;
    let area = ada.call("create_area", json!({ "name": "Engineering" })).await["id"].clone();
    ada.call("create_page", json!({ "area_id": area, "title": "Runbook" })).await;

    let (first, second) = tokio::join!(
        ada.call("export_pdf", json!({ "area_id": area })),
        ada.call("export_pdf", json!({ "area_id": area })),
    );

    for exported in [first, second] {
        let pdf = base64::engine::general_purpose::STANDARD.decode(exported["content"].as_str().unwrap()).unwrap();
        assert!(pdf.starts_with(b"%PDF-"));
    }
    server.stop().await;
}
