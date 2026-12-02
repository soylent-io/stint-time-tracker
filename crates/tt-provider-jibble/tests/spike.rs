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

/// Writes a raw body to `$SPIKE_DUMP/<name>.json` (for fixtures; sanitise
/// before committing: it holds ids and names).
fn dump(name: &str, body: &Value) {
    if let Ok(dir) = std::env::var("SPIKE_DUMP") {
        std::fs::write(
            format!("{dir}/{name}.json"),
            serde_json::to_string_pretty(body).unwrap(),
        )
        .unwrap();
    }
}

/// Second pass: catalog setup, hour entries, archived
/// listings, error bodies, and raw responses for the fixtures.
#[tokio::test]
#[ignore = "live Jibble API spike"]
#[allow(clippy::too_many_lines, clippy::many_single_char_names)] // throwaway spike
async fn spike_details() {
    let [id, secret] = require_env!("JIBBLE_CLIENT_ID", "JIBBLE_CLIENT_SECRET");
    let env = tt_core::test_env::var("JIBBLE_ENV").unwrap_or_default();
    if !env.eq_ignore_ascii_case("test") {
        eprintln!("skipped: the spike writes data; set JIBBLE_ENV=test");
        return;
    }
    let hosts = Hosts::for_env(&env);
    let (ws, tr, att) = (
        hosts.workspace.clone(),
        hosts.tracking.clone(),
        hosts.attendance.clone(),
    );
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
    let mut t = token.clone();
    t["access_token"] = json!("<redacted>");
    dump("token", &t);
    let person = token["personId"].as_str().unwrap().to_owned();
    let api = Api {
        http,
        token: token["access_token"].as_str().unwrap().to_owned(),
    };
    let post = |url: String, b: Value| {
        let api = &api;
        async move { api.send(reqwest::Method::POST, &url, Some(b)).await }
    };
    let patch = |url: String, b: Value| {
        let api = &api;
        async move { api.send(reqwest::Method::PATCH, &url, Some(b)).await }
    };

    let org = api.get(&format!("{ws}/Organizations")).await;
    dump("organizations", &org.1);
    let o = first(&org.1);
    for k in [
        "ITimeTrackingSettings/IsEditTimeEntriesAllowed",
        "ITimeTrackingSettings/IsActivityRequired",
        "ITimeTrackingSettings/IsProjectRequired",
        "ITimeTrackingSettings/VerificationMethod",
        "ITimeTrackingSettings/IsAreaRestrictionEnabled",
        "ITimeTrackingSettings/UnusualBehaviourReaction",
        "IClientBillingSettings/ExternalPlanName",
        "ISubscriptionSettings/TrialStarted",
    ] {
        println!("org {k} = {}", o[k]);
    }
    let me = api
        .get(&format!("{ws}/People({person})?$select=id,fullName"))
        .await;
    println!(
        "person: {} keys={:?} fullName present={}",
        me.0,
        keys(&me.1),
        me.1["fullName"].is_string()
    );
    dump("person", &me.1);

    // Catalog: create a client, project and activity once (test org only).
    let mut ids = Vec::new();
    for (set, body) in [
        ("Clients", json!({"name": "Stint spike client"})),
        ("Projects", json!({"name": "Stint spike project"})),
        ("Activities", json!({"name": "Stint spike activity"})),
    ] {
        let list = api.get(&format!("{ws}/{set}")).await;
        let existing = list.1["value"]
            .as_array()
            .and_then(|a| a.iter().find(|x| x["status"] != "Archived"))
            .map(|x| x["id"].clone());
        let id = if let Some(id) = existing {
            id
        } else {
            let r = post(format!("{ws}/{set}"), body).await;
            show(&format!("create {set}"), &r);
            r.1["id"].clone()
        };
        ids.push(id);
    }
    let (client, project, activity) = (ids[0].clone(), ids[1].clone(), ids[2].clone());
    if project.is_string() && client.is_string() {
        let r = patch(
            format!("{ws}/Projects({})", project.as_str().unwrap()),
            json!({"clientId": client}),
        )
        .await;
        show("project clientId", &r);
    }
    for (name, url) in [
        ("clients", format!("{ws}/Clients?$select=id,name,status")),
        (
            "projects",
            format!("{ws}/Projects?$expand=client($select=id,name)"),
        ),
        (
            "activities",
            format!("{ws}/Activities?$select=id,name,status"),
        ),
    ] {
        let r = api.get(&url).await;
        println!("{name}: {} item={}", r.0, first(&r.1));
        dump(name, &r.1);
    }

    let platform = json!({"clientVersion": "stint spike", "os": "macos", "deviceModel": "desktop", "deviceName": "Stint"});
    let now = Timestamp::now();
    let base = now - SignedDuration::from_hours(5);
    let punch = |kind: &str, at: Timestamp, note: &str, client_type: &str| {
        let mut b = json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "personId": person,
            "type": kind,
            "clientType": client_type,
            "platform": platform,
            "time": iso(at),
            "note": note,
        });
        if kind == "In" {
            b["projectId"] = project.clone();
            b["activityId"] = activity.clone();
        }
        b
    };
    let mut created: Vec<String> = Vec::new();
    let mut make = |b: Value| {
        created.push(b["id"].as_str().unwrap().to_owned());
        post(format!("{tr}/TimeEntries"), b)
    };

    // Clock in (backdated), LatestTimeEntry while clocked in.
    let r = make(punch("In", base, "spike A", "Web")).await;
    show("In", &r);
    dump("punch_created", &r.1);
    let latest = api
        .get(&format!("{tr}/People({person})/LatestTimeEntry"))
        .await;
    println!(
        "latest while in: {} type={} keys={:?}",
        latest.0,
        latest.1["type"],
        keys(&latest.1)
    );
    dump("latest", &latest.1);
    // clientType Desktop.
    let r = make(punch(
        "In",
        base + SignedDuration::from_mins(30),
        "spike desktop",
        "Desktop",
    ))
    .await;
    show("In clientType=Desktop", &r);
    let r = make(punch(
        "Out",
        base + SignedDuration::from_mins(60),
        "",
        "Web",
    ))
    .await;
    show("Out", &r);
    // Out while clocked out.
    let r = make(punch(
        "Out",
        base + SignedDuration::from_mins(70),
        "",
        "Web",
    ))
    .await;
    show("Out while clocked out", &r);
    // Future punch.
    let r = make(punch(
        "In",
        now + SignedDuration::from_hours(2),
        "future",
        "Web",
    ))
    .await;
    show("In in the future", &r);
    // Unknown project.
    let mut b = punch(
        "In",
        base + SignedDuration::from_mins(80),
        "bad project",
        "Web",
    );
    b["projectId"] = json!(uuid::Uuid::new_v4().to_string());
    let r = make(b).await;
    show("In with unknown project", &r);
    // Missing platform.
    let mut b = punch(
        "In",
        base + SignedDuration::from_mins(85),
        "no platform",
        "Web",
    );
    b.as_object_mut().unwrap().remove("platform");
    let r = make(b).await;
    show("In without platform", &r);
    // Duplicate id (full body).
    let dup = punch("In", base + SignedDuration::from_mins(90), "dup", "Web");
    let r = make(dup.clone()).await;
    show("In for dup", &r);
    let r = post(format!("{tr}/TimeEntries"), dup.clone()).await;
    println!("duplicate id: {} code={}", r.0, r.1["error"]["code"]);
    println!("duplicate id message={}", r.1["error"]["message"]);
    let r = make(punch(
        "Out",
        base + SignedDuration::from_mins(100),
        "",
        "Web",
    ))
    .await;
    show("Out 2", &r);
    // PATCH of an unknown id; PATCH time into the future.
    let r = patch(
        format!("{tr}/TimeEntries({})", uuid::Uuid::new_v4()),
        json!({"note": "x"}),
    )
    .await;
    show("PATCH unknown id", &r);
    let r = patch(
        format!("{tr}/TimeEntries({})", created[0]),
        json!({"time": iso(now + SignedDuration::from_hours(3))}),
    )
    .await;
    show("PATCH time into the future", &r);

    let today = now.to_zoned_datetime(jiff::tz::TimeZone::UTC).date();
    let from = today - SignedDuration::from_hours(2 * 24);
    let listed = api
        .get(&format!(
            "{tr}/TimeEntries?$filter=(belongsToDate ge {from} and personId eq {person})&$orderby=time asc"
        ))
        .await;
    dump("punches", &listed.1);
    for p in listed.1["value"].as_array().into_iter().flatten() {
        println!(
            "  listed {} type={} time={} status={} clientType={} prev={} next={}",
            p["note"],
            p["type"],
            p["time"],
            p["status"],
            p["clientType"],
            p["previousTimeEntryId"].is_string(),
            p["nextTimeEntryId"].is_string()
        );
    }

    // Hour entries with platform.
    let hour = json!({
        "id": uuid::Uuid::new_v4().to_string(),
        "personId": person,
        "date": (today - SignedDuration::from_hours(24)).to_string(),
        "duration": "PT30M",
        "note": "spike hour entry",
        "projectId": project,
        "activityId": activity,
        "clientType": "Web",
        "platform": platform,
    });
    let r = post(format!("{tr}/HourEntries"), hour.clone()).await;
    show("POST HourEntries", &r);
    dump("hour_entry_created", &r.1);
    if r.0 < 300 {
        let hid = r.1["id"].as_str().unwrap_or_default().to_owned();
        println!("  id kept={}", r.1["id"] == hour["id"]);
        let d = post(format!("{tr}/HourEntries"), hour.clone()).await;
        println!("hour duplicate: {} code={}", d.0, d.1["error"]["code"]);
        let mut nop = hour.clone();
        nop.as_object_mut().unwrap().remove("clientType");
        nop["id"] = json!(uuid::Uuid::new_v4().to_string());
        let n = post(format!("{tr}/HourEntries"), nop).await;
        show("POST HourEntries without clientType", &n);
        if let Some(nid) = n.1["id"].as_str() {
            let _ = patch(
                format!("{tr}/HourEntries({nid})"),
                json!({"status": "Archived"}),
            )
            .await;
        }
        let p = patch(
            format!("{tr}/HourEntries({hid})"),
            json!({"duration": "PT45M", "note": "spike edited", "date": today.to_string()}),
        )
        .await;
        show("PATCH HourEntries", &p);
        let g = api.get(&format!("{tr}/HourEntries({hid})")).await;
        println!("hour after patch: {} {}", g.0, g.1);
        let hl = api
            .get(&format!(
                "{tr}/HourEntries?$filter=(date ge {from} and personId eq {person})&$orderby=createdAt asc"
            ))
            .await;
        dump("hour_entries", &hl.1);
        let a = patch(
            format!("{tr}/HourEntries({hid})"),
            json!({"status": "Archived"}),
        )
        .await;
        show("archive HourEntries", &a);
        let hl = api
            .get(&format!(
                "{tr}/HourEntries?$filter=(date ge {from} and personId eq {person})"
            ))
            .await;
        println!(
            "hour entries after archive: statuses={:?}",
            hl.1["value"]
                .as_array()
                .map(|a| a.iter().map(|x| x["status"].clone()).collect::<Vec<_>>())
        );
    }

    // Pay periods.
    let pp = api
        .get(&format!(
            "{att}/PayPeriodSummary?$filter=personId eq {person}&$top=3"
        ))
        .await;
    println!("pay periods: {} {}", pp.0, pp.1);
    let defs = api.get(&format!("{ws}/PayPeriodDefinitions")).await;
    println!("pay period definitions: {} {}", defs.0, defs.1);

    // Archive everything; then list without a status filter.
    for c in created.iter().rev() {
        let r = patch(
            format!("{tr}/TimeEntries({c})"),
            json!({"status": "Archived"}),
        )
        .await;
        if r.0 >= 300 && r.0 != 404 {
            show("archive punch", &r);
        }
    }
    let listed = api
        .get(&format!(
            "{tr}/TimeEntries?$filter=(belongsToDate ge {from} and personId eq {person})"
        ))
        .await;
    println!(
        "punches after archive (no status filter): n={} statuses={:?}",
        listed.1["value"].as_array().map_or(0, Vec::len),
        listed.1["value"]
            .as_array()
            .map(|a| a.iter().map(|x| x["status"].clone()).collect::<Vec<_>>())
    );
    let latest = api
        .get(&format!("{tr}/People({person})/LatestTimeEntry"))
        .await;
    println!("latest after cleanup: {} {}", latest.0, latest.1);
}

/// Error bodies without the server stack trace (`error.innererror.trace`).
fn strip_trace(mut v: Value) -> Value {
    if let Some(e) = v.get_mut("error").and_then(Value::as_object_mut) {
        e.remove("innererror");
    }
    v
}

/// Third pass: full error bodies of rejected punches.
#[tokio::test]
#[ignore = "live Jibble API spike"]
#[allow(clippy::too_many_lines)] // throwaway spike
async fn spike_errors() {
    let [id, secret] = require_env!("JIBBLE_CLIENT_ID", "JIBBLE_CLIENT_SECRET");
    let env = tt_core::test_env::var("JIBBLE_ENV").unwrap_or_default();
    if !env.eq_ignore_ascii_case("test") {
        eprintln!("skipped: the spike writes data; set JIBBLE_ENV=test");
        return;
    }
    let hosts = Hosts::for_env(&env);
    let tr = hosts.tracking.clone();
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
    let person = token["personId"].as_str().unwrap().to_owned();
    let api = Api {
        http,
        token: token["access_token"].as_str().unwrap().to_owned(),
    };
    let now = Timestamp::now();
    let punch = |kind: &str, at: Timestamp| {
        json!({
            "id": uuid::Uuid::new_v4().to_string(), "personId": person, "type": kind,
            "clientType": "Web", "time": iso(at), "note": "spike errors",
            "platform": {"clientVersion": "stint spike", "os": "macos", "deviceModel": "desktop", "deviceName": "Stint"},
        })
    };
    let url = format!("{tr}/TimeEntries");
    let report = |name: &str, (status, body): (u16, Value)| {
        let body = strip_trace(body);
        println!("{name}: {status} {body}");
        dump(&format!("error_{name}"), &body);
    };
    let first_in = punch("In", now - SignedDuration::from_hours(2));
    let r = api
        .send(reqwest::Method::POST, &url, Some(first_in.clone()))
        .await;
    println!("setup In: {}", r.0);
    report(
        "duplicate_id",
        api.send(reqwest::Method::POST, &url, Some(first_in.clone()))
            .await,
    );
    report(
        "future",
        api.send(
            reqwest::Method::POST,
            &url,
            Some(punch("In", now + SignedDuration::from_hours(2))),
        )
        .await,
    );
    let mut bad = punch("In", now - SignedDuration::from_mins(90));
    bad["projectId"] = json!(uuid::Uuid::new_v4().to_string());
    report(
        "unknown_project",
        api.send(reqwest::Method::POST, &url, Some(bad)).await,
    );
    let out = punch("Out", now - SignedDuration::from_mins(60));
    let r = api
        .send(reqwest::Method::POST, &url, Some(out.clone()))
        .await;
    println!("setup Out: {}", r.0);
    report(
        "out_out",
        api.send(
            reqwest::Method::POST,
            &url,
            Some(punch("Out", now - SignedDuration::from_mins(30))),
        )
        .await,
    );
    report(
        "not_found",
        api.send(
            reqwest::Method::PATCH,
            &format!("{tr}/TimeEntries({})", uuid::Uuid::new_v4()),
            Some(json!({"note": "x"})),
        )
        .await,
    );
    // GET of an unknown id.
    let r = api
        .get(&format!("{tr}/TimeEntries({})", uuid::Uuid::new_v4()))
        .await;
    println!("GET unknown id: {} {}", r.0, strip_trace(r.1));
    for p in [&out, &first_in] {
        let r = api
            .send(
                reqwest::Method::PATCH,
                &format!("{tr}/TimeEntries({})", p["id"].as_str().unwrap()),
                Some(json!({"status": "Archived"})),
            )
            .await;
        println!("archive: {}", r.0);
    }
    // Archiving twice.
    report(
        "archive_twice",
        api.send(
            reqwest::Method::PATCH,
            &format!("{tr}/TimeEntries({})", first_in["id"].as_str().unwrap()),
            Some(json!({"status": "Archived"})),
        )
        .await,
    );
}

/// Archives every active punch and hour entry of the person from the last two
/// days, newest punch first (test organization only). Destructive for anyone
/// sharing the credentials: runs only with `SPIKE_ARCHIVE_RECENT=1`.
async fn archive_recent(id: &str, secret: &str, env: &str) {
    if std::env::var("SPIKE_ARCHIVE_RECENT").as_deref() != Ok("1") {
        return;
    }
    let hosts = Hosts::for_env(env);
    let http = reqwest::Client::new();
    let token: Value = http
        .post(hosts.token_url())
        .form(&[
            ("grant_type", "client_credentials"),
            ("client_id", id),
            ("client_secret", secret),
        ])
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let person = token["personId"].as_str().unwrap().to_owned();
    let api = Api {
        http,
        token: token["access_token"].as_str().unwrap().to_owned(),
    };
    let from = Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .date()
        - SignedDuration::from_hours(2 * 24);
    let tr = hosts.tracking;
    for (set, filter) in [
        ("TimeEntries", format!("belongsToDate ge {from}")),
        ("HourEntries", format!("date ge {from}")),
    ] {
        let list = api
            .get(&format!(
                "{tr}/{set}?$filter=({filter} and personId eq {person} and status eq 'Active')&$orderby=createdAt desc"
            ))
            .await;
        let mut items = list.1["value"].as_array().cloned().unwrap_or_default();
        items.sort_by(|a, b| b["time"].as_str().cmp(&a["time"].as_str()));
        for item in items {
            let r = api
                .send(
                    reqwest::Method::PATCH,
                    &format!("{tr}/{set}({})", item["id"].as_str().unwrap()),
                    Some(json!({"status": "Archived"})),
                )
                .await;
            show(&format!("archive leftover {set}"), &(r.0, strip_trace(r.1)));
        }
    }
}

/// The provider's own write paths against the test environment: start,
/// switch, stop, edit, delete, hour entries; each checked with `list`.
#[tokio::test]
#[ignore = "live Jibble API spike"]
#[allow(clippy::too_many_lines)] // throwaway spike
async fn provider_live() {
    use tt_core::model::{AccountId, RemoteRef, SyncMode, SyncTarget, TimeEntry};
    use tt_core::provider::{DateRange, Provider, RemoteEntry};
    use tt_provider_jibble::Jibble;

    let [id, secret] = require_env!("JIBBLE_CLIENT_ID", "JIBBLE_CLIENT_SECRET");
    let env = tt_core::test_env::var("JIBBLE_ENV").unwrap_or_default();
    if !env.eq_ignore_ascii_case("test") {
        eprintln!("skipped: the spike writes data; set JIBBLE_ENV=test");
        return;
    }
    let jibble = Jibble::new(
        Hosts::for_env(&env),
        &tt_provider_jibble::provider::credentials(&id, &secret),
    );
    let identity = jibble.verify().await.expect("verify");
    println!(
        "verify: person set={} org set={} warnings={:?}",
        !identity.person.is_empty(),
        !identity.organization.is_empty(),
        identity.warnings
    );
    let catalog = jibble.catalog().await.expect("catalog");
    let project = catalog.active().projects.first().map(|p| p.id.clone());
    let activity = catalog.active().activities.first().map(|a| a.id.clone());
    let account = AccountId::new();
    let target = |mode: SyncMode, key: &str, remote: Option<RemoteRef>| SyncTarget {
        project_id: project.clone(),
        activity_id: activity.clone(),
        request_key: format!("{key}-{}", uuid::Uuid::new_v4()),
        remote,
        ..SyncTarget::new(account, mode)
    };
    let entry = |start: Timestamp, end: Option<Timestamp>, note: &str| {
        let mut e = TimeEntry::started(start);
        e.end = end;
        e.description = note.into();
        e
    };
    let now = Timestamp::now();
    let t0 = Timestamp::from_second(now.as_second() - 4 * 3600).unwrap();
    let min = |m: i64| t0 + SignedDuration::from_mins(m);
    let range = DateRange::new(t0 - SignedDuration::from_hours(1), now);
    let find = |list: &[RemoteEntry], key: &str| list.iter().find(|e| e.remote.key == key).cloned();
    // Earlier runs' punches and hour entries (test organization only).
    archive_recent(&id, &secret, &env).await;

    // Start A (backdated), switch to B, stop B.
    let a = entry(min(0), None, "live A");
    let ra = jibble
        .start(&a, &target(SyncMode::ClockInOut, "a", None))
        .await
        .expect("start A");
    let mut a_done = a.clone();
    a_done.end = Some(min(30));
    let b = entry(min(30), None, "live B");
    let (ra, rb) = jibble
        .switch(
            &a_done,
            &target(SyncMode::ClockInOut, "a", Some(ra)),
            &b,
            &target(SyncMode::ClockInOut, "b", None),
        )
        .await
        .expect("switch");
    let mut b_done = b.clone();
    b_done.end = Some(min(60));
    let rb = jibble
        .stop(&b_done, &target(SyncMode::ClockInOut, "b", Some(rb)))
        .await
        .expect("stop B");
    let list = jibble.list(range).await.expect("list");
    let la = find(&list, &ra.key).expect("A listed");
    let lb = find(&list, &rb.key).expect("B listed");
    println!(
        "after switch+stop: A {}..{:?} next_in={:?}; B {}..{:?} out={:?}; matches A={} B={}",
        la.start,
        la.end,
        la.remote.get("next_in").is_some(),
        lb.start,
        lb.end,
        lb.remote.get("out").is_some(),
        jibble.matches_local(&a_done, &target(SyncMode::ClockInOut, "a", None), &la),
        jibble.matches_local(&b_done, &target(SyncMode::ClockInOut, "b", None), &lb),
    );
    assert_eq!((la.end, lb.end), (Some(min(30)), Some(min(60))));

    // Edit B: 30..60 → 35..70 (moves the shared boundary and the Out).
    let mut b_edit = b_done.clone();
    b_edit.start = min(35);
    b_edit.end = Some(min(70));
    b_edit.description = "live B edited".into();
    let rb = jibble
        .update(
            &b_done,
            &b_edit,
            &target(SyncMode::ClockInOut, "b-edit", Some(rb)),
        )
        .await
        .expect("edit B");
    let list = jibble.list(range).await.expect("list");
    let lb = find(&list, &rb.key).expect("B listed");
    let la = find(&list, &ra.key).expect("A listed");
    println!(
        "after edit: A ends {:?}; B {}..{:?} note={:?}",
        la.end, lb.start, lb.end, lb.description
    );
    assert_eq!(
        (la.end, lb.start, lb.end),
        (Some(min(35)), min(35), Some(min(70)))
    );

    // Delete B (started by a switch): A must still end at B's start.
    jibble
        .delete(
            &b_edit,
            &target(SyncMode::ClockInOut, "b-del", Some(rb.clone())),
        )
        .await
        .expect("delete B");
    let list = jibble.list(range).await.expect("list");
    let la = find(&list, &ra.key).expect("A listed");
    println!(
        "after delete B: A ends {:?}; B deleted={:?}",
        la.end,
        find(&list, &rb.key).map(|e| e.deleted)
    );
    assert_eq!(la.end, Some(min(35)));

    // Hour entry: create, edit, delete.
    let h = entry(min(90), Some(min(135)), "live hours");
    let rh = jibble
        .stop(&h, &target(SyncMode::HourEntry, "h", None))
        .await
        .expect("hour entry");
    let mut h_edit = h.clone();
    h_edit.end = Some(min(150));
    jibble
        .update(
            &h,
            &h_edit,
            &target(SyncMode::HourEntry, "h-edit", Some(rh.clone())),
        )
        .await
        .expect("edit hour entry");
    let list = jibble.list(range).await.expect("list");
    let lh = find(&list, &rh.key).expect("hour entry listed");
    println!(
        "hour entry: {:?} long, matches={}",
        lh.end.map(|e| e - lh.start),
        jibble.matches_local(&h_edit, &target(SyncMode::HourEntry, "h", None), &lh)
    );
    jibble
        .delete(&h_edit, &target(SyncMode::HourEntry, "h-del", Some(rh)))
        .await
        .expect("delete hour entry");

    // C 200..210 moved past its own end to 215..225, then back to 190..195.
    let c = entry(min(200), Some(min(210)), "live C");
    let rc = jibble
        .create(&c, &target(SyncMode::ClockInOut, "c", None))
        .await
        .expect("create C");
    let mut c_later = c.clone();
    c_later.start = min(215);
    c_later.end = Some(min(225));
    let rc = jibble
        .update(
            &c,
            &c_later,
            &target(SyncMode::ClockInOut, "c-later", Some(rc)),
        )
        .await
        .expect("move C later");
    let mut c_earlier = c_later.clone();
    c_earlier.start = min(190);
    c_earlier.end = Some(min(195));
    let rc = jibble
        .update(
            &c_later,
            &c_earlier,
            &target(SyncMode::ClockInOut, "c-earlier", Some(rc)),
        )
        .await
        .expect("move C earlier");
    let lc = find(&jibble.list(range).await.expect("list"), &rc.key).expect("C listed");
    println!("C: {}..{:?}", lc.start, lc.end);
    assert_eq!((lc.start, lc.end), (min(190), Some(min(195))));
    jibble
        .delete(&c_earlier, &target(SyncMode::ClockInOut, "c-del", Some(rc)))
        .await
        .expect("delete C");

    // Delete A with the remote ids of a pull (B's Out now ends A).
    let ra = find(&jibble.list(range).await.expect("list"), &ra.key)
        .expect("A listed")
        .remote;
    println!("A after pull: out={:?}", ra.get("out").is_some());
    jibble
        .delete(
            &a_done,
            &target(SyncMode::ClockInOut, "a-del", Some(ra.clone())),
        )
        .await
        .expect("delete A");
    // Deleting again: already archived counts as done.
    jibble
        .delete(&a_done, &target(SyncMode::ClockInOut, "a-del2", Some(ra)))
        .await
        .expect("delete A twice");
    let list = jibble.list(range).await.expect("list");
    println!(
        "after cleanup: active entries={}",
        list.iter().filter(|e| !e.deleted).count()
    );
    jibble.ping().await.expect("ping");
}
