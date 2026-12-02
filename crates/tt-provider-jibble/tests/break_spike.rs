//! Break spike (change `add-breaks`, `API_NOTES.md` B1–B4) against the Jibble test
//! organization. Manual only:
//!
//! `cargo test -p tt-provider-jibble --test break_spike -- --ignored --nocapture`
//!
//! Prints status codes, field names, types and error texts — never tokens,
//! credential values or names. Every punch it creates is archived again, so
//! the person ends clocked out.

use jiff::{SignedDuration, Timestamp};
use serde_json::{Value, json};
use tt_core::require_env;
use tt_provider_jibble::Hosts;

struct Api {
    http: reqwest::Client,
    token: String,
}

impl Api {
    async fn send(&self, method: reqwest::Method, url: &str, body: Option<Value>) -> (u16, Value) {
        let mut req = self.http.request(method, url).bearer_auth(&self.token);
        if let Some(b) = body {
            req = req.json(&b);
        }
        let resp = req.send().await.expect("request");
        let status = resp.status().as_u16();
        let text = resp.text().await.unwrap_or_default();
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }
}

fn keys(v: &Value) -> Vec<String> {
    match v {
        Value::Object(m) => m.keys().cloned().collect(),
        _ => vec![],
    }
}

/// Error texts are shown; successful bodies only as field names.
fn show(label: &str, (status, body): &(u16, Value)) {
    if *status < 300 {
        println!("{label}: {status} keys={:?}", keys(body));
    } else {
        let text = body.to_string();
        println!("{label}: {status} {}", &text[..text.len().min(600)]);
    }
}

fn iso(t: Timestamp) -> String {
    t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[tokio::test]
#[ignore = "live Jibble break spike"]
#[allow(clippy::too_many_lines)] // throwaway spike
async fn break_spike() {
    let [id, secret] = require_env!("JIBBLE_CLIENT_ID", "JIBBLE_CLIENT_SECRET");
    let env = tt_core::test_env::var("JIBBLE_ENV").unwrap_or_default();
    if !env.eq_ignore_ascii_case("test") {
        eprintln!("skipped: the spike writes data; set JIBBLE_ENV=test");
        return;
    }
    let hosts = Hosts::for_env(&env);
    let _ = rustls::crypto::ring::default_provider().install_default();
    let http = reqwest::Client::new();
    let token: Value = http
        .post(hosts.token_url())
        .form(&[
            ("grant_type", "client_credentials"),
            ("client_id", id.as_str()),
            ("client_secret", secret.as_str()),
        ])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let person = token["personId"].as_str().expect("personId").to_owned();
    let api = Api {
        http,
        token: token["access_token"].as_str().unwrap().to_owned(),
    };
    let ws = hosts.workspace.as_str();
    let tr = hosts.tracking.as_str();

    // B2: the person's schedule.
    let p = api
        .send(
            reqwest::Method::GET,
            &format!("{ws}/People({person})?$select=id,scheduleId"),
            None,
        )
        .await;
    show("people select scheduleId", &p);
    let schedule_id = p.1["scheduleId"].as_str().map(str::to_owned);
    println!("person has schedule id: {}", schedule_id.is_some());

    let s = api
        .send(reqwest::Method::GET, &format!("{ws}/Schedules"), None)
        .await;
    show("schedules", &s);
    let schedules = s.1["value"].as_array().cloned().unwrap_or_default();
    println!("schedules: {}", schedules.len());
    let mut break_ids = Vec::new();
    for (i, sc) in schedules.iter().enumerate() {
        let breaks = sc["breaks"].as_array().cloned().unwrap_or_default();
        println!(
            "schedule {i}: keys={:?} is_person's={} breaksType={} breaks={}",
            keys(sc),
            schedule_id.as_deref() == sc["id"].as_str(),
            sc["breaksType"],
            breaks.len()
        );
        if let Some(b) = breaks.first() {
            println!(
                "  break keys={:?} duration={} from={} to={}",
                keys(b),
                b["duration"],
                b["from"],
                b["to"]
            );
        }
        if schedule_id.is_none() || schedule_id.as_deref() == sc["id"].as_str() {
            break_ids.extend(
                breaks
                    .iter()
                    .filter_map(|b| b["id"].as_str().map(str::to_owned)),
            );
        }
    }
    println!("break ids usable: {}", break_ids.len());

    // B1: In, Out with breakId (break), In (ends the break), Out.
    let now = Timestamp::now();
    let at = |mins: i64| iso(now - SignedDuration::from_mins(mins));
    let platform = json!({"clientVersion": "stint spike", "os": std::env::consts::OS, "deviceModel": "desktop", "deviceName": "Stint"});
    let mut created = Vec::new();
    let mut punch = async |kind: &str, mins: i64, extra: Value| {
        let pid = uuid::Uuid::new_v4().to_string();
        let mut body = json!({"id": pid, "personId": person, "type": kind, "time": at(mins), "clientType": "Web", "platform": platform});
        if let (Value::Object(b), Value::Object(e)) = (&mut body, extra) {
            b.extend(e);
        }
        let r = api
            .send(
                reqwest::Method::POST,
                &format!("{tr}/TimeEntries"),
                Some(body),
            )
            .await;
        if r.0 < 300 {
            created.push(pid.clone());
        }
        (pid, r)
    };
    let (_, r) = punch("In", 9, json!({})).await;
    println!("In: {}", r.0);
    let typed = break_ids.first().cloned();
    let (brk1, r) = punch("Out", 7, json!({"breakId": typed})).await;
    show("Out with breakId", &r);
    println!(
        "Out with breakId echoes breakId: {}",
        !r.1["breakId"].is_null()
    );
    let (brk2, r) = punch("In", 5, json!({})).await;
    println!("In ends break: {}", r.0);
    let (_, r) = punch("Out", 3, json!({})).await;
    println!("Out: {}", r.0);

    // B3: how breaks are listed.
    let today = now.strftime("%Y-%m-%d").to_string();
    let list = api
        .send(
            reqwest::Method::GET,
            &format!("{tr}/TimeEntries?$filter=(belongsToDate ge {today} and personId eq {person})&$orderby=time asc"),
            None,
        )
        .await;
    for e in list.1["value"].as_array().into_iter().flatten() {
        let Some(eid) = e["id"].as_str() else {
            continue;
        };
        if eid == brk1 || eid == brk2 {
            println!(
                "listed {}: type={} breakId set={}",
                if eid == brk1 {
                    "break start"
                } else {
                    "break end"
                },
                e["type"],
                !e["breakId"].is_null()
            );
        }
    }

    // B4: PATCH a break punch's breakId and time.
    if created.contains(&brk1) && break_ids.len() > 1 {
        let other = break_ids.get(1).or(break_ids.first()).cloned();
        let r = api
            .send(
                reqwest::Method::PATCH,
                &format!("{tr}/TimeEntries({brk1})"),
                Some(json!({"breakId": other, "time": at(8)})),
            )
            .await;
        show("patch break breakId+time", &r);
    }

    // Clean up: newest first, so the person ends clocked out.
    for pid in created.iter().rev() {
        let r = api
            .send(
                reqwest::Method::PATCH,
                &format!("{tr}/TimeEntries({pid})"),
                Some(json!({"status": "Archived"})),
            )
            .await;
        println!("archive: {}", r.0);
    }
    let latest = api
        .send(
            reqwest::Method::GET,
            &format!("{tr}/People({person})/LatestTimeEntry"),
            None,
        )
        .await;
    println!(
        "latest after cleanup: {} type={}",
        latest.0, latest.1["type"]
    );
}
