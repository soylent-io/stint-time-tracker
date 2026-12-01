//! API spike (task 1.1) against the Jibble test organization. Manual only:
//!
//! `cargo test -p tt-provider-jibble --test spike -- --ignored --nocapture`
//!
//! Prints status codes, field names and error texts — never tokens or
//! credential values. Every punch and hour entry it creates is archived again.

use jiff::civil::Date;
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

    async fn get(&self, url: &str) -> (u16, Value) {
        self.send(reqwest::Method::GET, url, None).await
    }
}

fn keys(v: &Value) -> Vec<String> {
    match v {
        Value::Object(m) => m.keys().cloned().collect(),
        _ => vec![],
    }
}

fn first(v: &Value) -> Value {
    v["value"].get(0).cloned().unwrap_or(Value::Null)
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
#[ignore = "live Jibble API spike"]
#[allow(clippy::too_many_lines, clippy::many_single_char_names, non_snake_case)] // throwaway spike
async fn spike() {
    let [id, secret] = require_env!("JIBBLE_CLIENT_ID", "JIBBLE_CLIENT_SECRET");
    // Writes (punches, hour entries) only against the test environment.
    let env = tt_core::test_env::var("JIBBLE_ENV").unwrap_or_default();
    if !env.eq_ignore_ascii_case("test") {
        eprintln!("skipped: the spike writes data; set JIBBLE_ENV=test");
        return;
    }
    let hosts = Hosts::for_env(&env);
    let (identity, workspace, tracking, attendance) = (
        hosts.token_url(),
        hosts.workspace,
        hosts.tracking,
        hosts.attendance,
    );
    let (IDENTITY, WORKSPACE, TRACKING, ATTENDANCE) = (
        identity.as_str(),
        workspace.as_str(),
        tracking.as_str(),
        attendance.as_str(),
    );
    let _ = rustls::crypto::ring::default_provider().install_default();
    let http = reqwest::Client::new();

    // 1. Token.
    let resp = http
        .post(IDENTITY)
        .form(&[
            ("grant_type", "client_credentials"),
            ("client_id", id.as_str()),
            ("client_secret", secret.as_str()),
        ])
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let token: Value = resp.json().await.unwrap();
    println!(
        "token: {status} keys={:?} expires_in={} error={} {}",
        keys(&token),
        token["expires_in"],
        token["error"],
        token["error_description"]
    );
    let env_shape = |v: &str| {
        format!(
            "len={} uuid={} trimmed={}",
            v.len(),
            uuid::Uuid::parse_str(v.trim()).is_ok(),
            v == v.trim()
        )
    };
    println!("client id {} / secret len={}", env_shape(&id), secret.len());
    let person = token["personId"].as_str().expect("personId").to_owned();
    let api = Api {
        http,
        token: token["access_token"].as_str().unwrap().to_owned(),
    };

    // Bad credentials.
    let bad = api
        .http
        .post(IDENTITY)
        .form(&[
            ("grant_type", "client_credentials"),
            ("client_id", "nope"),
            ("client_secret", "nope"),
        ])
        .send()
        .await
        .unwrap();
    println!(
        "bad credentials: {} {}",
        bad.status(),
        bad.text().await.unwrap_or_default()
    );
    let resp = api
        .http
        .get(format!("{TRACKING}/People({person})/LatestTimeEntry"))
        .bearer_auth("invalid")
        .send()
        .await
        .unwrap();
    println!("invalid token: {}", resp.status());

    // 2. Organization settings.
    let org = api.get(&format!("{WORKSPACE}/Organizations")).await;
    show("organizations", &org);
    let o = first(&org.1);
    for (k, v) in o.as_object().into_iter().flatten() {
        let lk = k.to_lowercase();
        if [
            "zone",
            "selfie",
            "face",
            "location",
            "offline",
            "device",
            "kiosk",
            "geo",
            "clock",
            "break",
            "timesheet",
            "approval",
            "lock",
            "web",
            "mobile",
            "desktop",
            "rounding",
            "auto",
        ]
        .iter()
        .any(|w| lk.contains(w))
        {
            println!("  org {k} = {v}");
        }
    }
    println!(
        "  org other keys: {:?}",
        keys(&o)
            .into_iter()
            .filter(|k| k.starts_with('I'))
            .collect::<Vec<_>>()
    );

    // Who am I: role.
    let me = api
        .get(&format!(
            "{WORKSPACE}/People({person})?$select=id,role,status"
        ))
        .await;
    println!("me: {} role={} keys={:?}", me.0, me.1["role"], keys(&me.1));

    // 3. Catalog.
    for (label, url) in [
        ("clients", format!("{WORKSPACE}/Clients")),
        (
            "projects",
            format!("{WORKSPACE}/Projects?$expand=client($select=id,name)"),
        ),
        ("activities", format!("{WORKSPACE}/Activities")),
    ] {
        let r = api.get(&url).await;
        let n = r.1["value"].as_array().map_or(0, Vec::len);
        println!(
            "{label}: {} n={n} item keys={:?} statuses={:?}",
            r.0,
            keys(&first(&r.1)),
            r.1["value"]
                .as_array()
                .map(|a| a.iter().map(|x| x["status"].clone()).collect::<Vec<_>>())
        );
    }
    let projects = api.get(&format!("{WORKSPACE}/Projects")).await;
    let project = projects.1["value"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["status"] != "Archived"))
        .map(|p| p["id"].clone());
    let activities = api.get(&format!("{WORKSPACE}/Activities")).await;
    let activity = activities.1["value"]
        .as_array()
        .and_then(|a| a.iter().find(|p| p["status"] != "Archived"))
        .map(|p| p["id"].clone());
    println!(
        "using project={} activity={}",
        project.is_some(),
        activity.is_some()
    );

    // 4. Latest punch.
    let latest = api
        .get(&format!("{TRACKING}/People({person})/LatestTimeEntry"))
        .await;
    println!(
        "latest: {} keys={:?} type={} status={}",
        latest.0,
        keys(&latest.1),
        latest.1["type"],
        latest.1["status"]
    );

    // 5. Full punch fields (audit fields?).
    let today = Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .date();
    let list_url = |from: Date| {
        format!(
            "{TRACKING}/TimeEntries?$filter=(belongsToDate ge {from} and personId eq {person})&$orderby=time asc"
        )
    };
    let existing = api
        .get(&list_url(today - SignedDuration::from_hours(30 * 24)))
        .await;
    println!(
        "punches (30 d): {} n={} keys={:?}",
        existing.0,
        existing.1["value"].as_array().map_or(0, Vec::len),
        keys(&first(&existing.1))
    );

    // Clock out first if clocked in, so the spike starts from a clean state.
    let base = Timestamp::now() - SignedDuration::from_hours(3);
    let mut created: Vec<String> = Vec::new();
    let punch = |kind: &str, at: Timestamp, note: &str| {
        let mut b = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "personId": person,
            "type": kind,
            "clientType": "Web",
            "platform": {"clientVersion": "stint spike", "os": "macOS", "deviceModel": "Mac", "deviceName": "spike"},
            "time": iso(at),
            "note": note,
        });
        if kind == "In" {
            if let Some(p) = &project {
                b["projectId"] = p.clone();
            }
            if let Some(a) = &activity {
                b["activityId"] = a.clone();
            }
        }
        b
    };
    let post = |b: Value| async {
        api.send(
            reqwest::Method::POST,
            &format!("{TRACKING}/TimeEntries"),
            Some(b),
        )
        .await
    };

    if latest.1["type"] == "In" {
        let r = post(punch(
            "Out",
            Timestamp::now() - SignedDuration::from_hours(4),
            "spike reset",
        ))
        .await;
        show("reset Out (backdated 4h)", &r);
    }

    // 6. Backdated In.
    let in1 = punch("In", base, "spike A");
    let r = post(in1.clone()).await;
    show("In with past time (now-3h)", &r);
    if r.0 < 300 {
        created.push(in1["id"].as_str().unwrap().to_owned());
        println!(
            "  returned time={} belongsToDate={} localTime={}",
            r.1["time"], r.1["belongsToDate"], r.1["localTime"]
        );
    }

    // 8. Duplicate id.
    let r = post(in1.clone()).await;
    show("duplicate id", &r);

    // 7. Switch: In while clocked in.
    let in2 = punch("In", base + SignedDuration::from_mins(60), "spike B");
    let r = post(in2.clone()).await;
    show("In while clocked in (switch)", &r);
    if r.0 < 300 {
        created.push(in2["id"].as_str().unwrap().to_owned());
    }

    // 10. Backdated In inside the existing session (between A and B).
    let in3 = punch("In", base + SignedDuration::from_mins(30), "spike split");
    let r = post(in3.clone()).await;
    show("backdated In inside session", &r);
    if r.0 < 300 {
        created.push(in3["id"].as_str().unwrap().to_owned());
    }

    // Out.
    let out = punch("Out", base + SignedDuration::from_mins(120), "");
    let r = post(out.clone()).await;
    show("Out (past)", &r);
    if r.0 < 300 {
        created.push(out["id"].as_str().unwrap().to_owned());
    }

    // 9. PATCH punch time.
    if let Some(first_id) = created.first() {
        let r = api
            .send(
                reqwest::Method::PATCH,
                &format!("{TRACKING}/TimeEntries/{first_id}"),
                Some(json!({"time": iso(base - SignedDuration::from_mins(15))})),
            )
            .await;
        show("PATCH time", &r);
        let r = api
            .send(
                reqwest::Method::PATCH,
                &format!("{TRACKING}/TimeEntries({first_id})"),
                Some(json!({"note": "spike A edited"})),
            )
            .await;
        show("PATCH note (paren key)", &r);
        let r = api
            .get(&format!("{TRACKING}/TimeEntries({first_id})"))
            .await;
        println!(
            "get punch: {} time={} note={} keys={:?}",
            r.0,
            r.1["time"],
            r.1["note"],
            keys(&r.1)
        );
        for k in keys(&r.1) {
            let lk = k.to_lowercase();
            if lk.contains("by")
                || lk.contains("modif")
                || lk.contains("updat")
                || lk.contains("creat")
                || lk.contains("edit")
                || lk.contains("origin")
                || lk.contains("source")
                || lk.contains("status")
                || lk.contains("client")
                || lk.contains("platform")
                || lk.contains("offline")
                || lk.contains("approv")
                || lk.contains("lock")
            {
                println!("  punch {k} = {}", r.1[&k]);
            }
        }
    }

    // Listing: which punches, with what types and times.
    let listed = api
        .get(&list_url(today - SignedDuration::from_hours(2 * 24)))
        .await;
    for p in listed.1["value"].as_array().into_iter().flatten() {
        if created.iter().any(|c| p["id"] == *c) {
            println!(
                "  listed {} type={} time={} belongsToDate={} status={}",
                p["note"], p["type"], p["time"], p["belongsToDate"], p["status"]
            );
        }
    }
    let with_archived = api.get(&format!("{TRACKING}/TimeEntries?$filter=(belongsToDate ge {} and personId eq {person} and status eq 'Archived')", today - SignedDuration::from_hours(2 * 24))).await;
    println!(
        "archived filter: {} n={}",
        with_archived.0,
        with_archived.1["value"].as_array().map_or(0, Vec::len)
    );

    // 12. Hour entries.
    let hour = json!({
        "id": uuid::Uuid::new_v4().to_string(),
        "personId": person,
        "date": (today - SignedDuration::from_hours(24)).to_string(),
        "duration": "PT30M",
        "note": "spike hour entry",
        "projectId": project,
        "activityId": activity,
    });
    let r = api
        .send(
            reqwest::Method::POST,
            &format!("{TRACKING}/HourEntries"),
            Some(hour.clone()),
        )
        .await;
    show("POST HourEntries", &r);
    if r.0 < 300 {
        let hid = r.1["id"]
            .as_str()
            .map_or_else(|| hour["id"].as_str().unwrap().to_owned(), str::to_owned);
        println!(
            "  hour entry keys={:?} id_kept={}",
            keys(&r.1),
            r.1["id"] == hour["id"]
        );
        let dup = api
            .send(
                reqwest::Method::POST,
                &format!("{TRACKING}/HourEntries"),
                Some(hour.clone()),
            )
            .await;
        show("POST HourEntries duplicate id", &dup);
        let p = api
            .send(
                reqwest::Method::PATCH,
                &format!("{TRACKING}/HourEntries({hid})"),
                Some(json!({"duration": "PT45M", "note": "spike edited"})),
            )
            .await;
        show("PATCH HourEntries", &p);
        let g = api.get(&format!("{TRACKING}/HourEntries({hid})")).await;
        println!(
            "get hour entry: {} duration={} keys={:?}",
            g.0,
            g.1["duration"],
            keys(&g.1)
        );
        for k in keys(&g.1) {
            let lk = k.to_lowercase();
            if lk.contains("by")
                || lk.contains("modif")
                || lk.contains("updat")
                || lk.contains("creat")
            {
                println!("  hour {k} = {}", g.1[&k]);
            }
        }
        let a = api
            .send(
                reqwest::Method::PATCH,
                &format!("{TRACKING}/HourEntries({hid})"),
                Some(json!({"status": "Archived"})),
            )
            .await;
        show("archive HourEntries", &a);
    }

    // 13. Pay periods.
    let pp = api.get(&format!("{ATTENDANCE}/PayPeriodSummary?$filter=personId eq {person}&$top=3&$orderby=endDate desc")).await;
    println!(
        "pay periods: {} n={} keys={:?}",
        pp.0,
        pp.1["value"].as_array().map_or(0, Vec::len),
        keys(&first(&pp.1))
    );
    for p in pp.1["value"].as_array().into_iter().flatten() {
        println!(
            "  period {}..{} status={} locked={}",
            p["startDate"], p["endDate"], p["status"], p["locked"]
        );
    }
    let defs = api.get(&format!("{WORKSPACE}/PayPeriodDefinitions")).await;
    show("pay period definitions", &defs);

    // 14. Clean up: archive every punch created here.
    for c in created.iter().rev() {
        let r = api
            .send(
                reqwest::Method::PATCH,
                &format!("{TRACKING}/TimeEntries/{c}"),
                Some(json!({"status": "Archived"})),
            )
            .await;
        show("archive punch", &r);
    }
    let latest = api
        .get(&format!("{TRACKING}/People({person})/LatestTimeEntry"))
        .await;
    println!(
        "latest after cleanup: {} type={} status={}",
        latest.0, latest.1["type"], latest.1["status"]
    );
}
