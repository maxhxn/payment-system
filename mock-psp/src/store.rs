use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Serialize)]
pub struct PspSession {
    pub psp_reference: String,
    pub order_id: Uuid,
    pub checkout_id: Uuid,
    pub amount: i64,
    pub currency: String,
    pub status: String,
    pub redirect_url: String,
    pub callback_url: String,
    pub failure_reason: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub struct CreateSessionRequest {
    pub order_id: Uuid,
    pub checkout_id: Uuid,
    pub payer_account_id: Uuid,
    pub merchant_account_id: Uuid,
    pub amount: i64,
    pub currency: String,
    pub callback_url: String,
}

#[derive(Serialize, Deserialize)]
pub struct CreateSessionResponse {
    pub psp_reference: String,
    pub status: String,
    pub redirect_url: String,
}

#[derive(Serialize)]
pub struct WebhookPayload {
    pub order_id: Uuid,
    pub checkout_id: Uuid,
    pub status: String,
    pub psp_reference: String,
    pub failure_reason: Option<String>,
}

pub fn new_session(req: &CreateSessionRequest) -> PspSession {
    let psp_reference = format!("psp_{}", Uuid::new_v4());
    PspSession {
        redirect_url: format!("http://mock-psp.local/pay/{}", psp_reference),
        psp_reference,
        order_id: req.order_id,
        checkout_id: req.checkout_id,
        amount: req.amount,
        currency: req.currency.clone(),
        status: "pending".to_string(),
        callback_url: req.callback_url.clone(),
        failure_reason: None,
    }
}

pub fn decide_outcome(
    amount: i64,
    roll: u8,
    fail_rate_percent: u8,
) -> (&'static str, Option<String>) {
    if amount % 100 == 13 || roll < fail_rate_percent {
        ("failed", Some("mock_psp_declined".to_string()))
    } else {
        ("success", None)
    }
}

pub fn find_by_reference<'a>(
    sessions: &'a HashMap<Uuid, PspSession>,
    psp_reference: &str,
) -> Option<&'a PspSession> {
    sessions.values().find(|s| s.psp_reference == psp_reference)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(amount: i64) -> CreateSessionRequest {
        CreateSessionRequest {
            order_id: Uuid::new_v4(),
            checkout_id: Uuid::new_v4(),
            payer_account_id: Uuid::new_v4(),
            merchant_account_id: Uuid::new_v4(),
            amount,
            currency: "USD".into(),
            callback_url: "http://localhost/webhooks/psp".into(),
        }
    }

    #[test]
    fn creates_pending_session() {
        let s = new_session(&request(1000));
        assert_eq!(s.status, "pending");
        assert!(s.redirect_url.contains(&s.psp_reference));
    }

    #[test]
    fn deterministic_failure_amount() {
        assert_eq!(decide_outcome(1013, 100, 0).0, "failed");
    }

    #[test]
    fn failure_rate_and_success() {
        assert_eq!(decide_outcome(1000, 5, 10).0, "failed");
        assert_eq!(decide_outcome(1000, 50, 10).0, "success");
    }

    #[test]
    fn finds_session_by_reference() {
        let mut map = HashMap::new();
        let s = new_session(&request(1000));
        map.insert(s.order_id, s.clone());
        assert_eq!(
            find_by_reference(&map, &s.psp_reference).unwrap().order_id,
            s.order_id
        );
        assert!(find_by_reference(&map, "missing").is_none());
    }
}
