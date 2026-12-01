//! Sizes and costs for results/M5.md, from the real prompt and grounding code
//! on a made-up but realistic profile (résumé, project notes, job
//! description):
//! - the fixed prefix's size against OpenAI's 1,024-token cache threshold;
//! - the index's build and query times;
//! - a prepared set's tokens and dollars at GPT-6 Luna's list price, with and
//!   without the prompt cache;
//! - one live answer's cost.
//!
//! Token counts are ESTIMATES at four characters a token (no tokenizer ships
//! with BrainCue); real counts come from the provider's usage at run time.
//!
//! `cargo run -p bc-core --example costs`

use bc_core::answer::matcher::eval::fixture;
use bc_core::answer::prepare::{SET_SIZE, TOKEN_CAP};
use bc_core::answer::prompts::{self, PromptSource, SessionContext};
use bc_core::docs::{parse_bytes, DocKind};
use bc_core::grounding::Grounding;
use bc_core::provider::llm::estimate_tokens as est;
use bc_core::sessions::{Scenario, SessionKind, SetupMode};
use bc_core::settings::Settings;
use bc_core::store::Store;
use bc_core::{documents, profiles};

const RESUME: &str = "Alex Morgan
Senior Backend Engineer · Lisbon · alex@example.com

Summary
Backend engineer with 8 years building payment and order systems in Go and Postgres. Led zero-downtime migrations, owns on-call for money-moving services, and mentors engineers.

Experience
Acme Pay — Senior Backend Engineer, 2021–present
- Led the ledger migration from MySQL to Postgres with zero downtime: dual writes for two weeks, row-level reconciliation, one rollback flag.
- Own the settlement service in Go: 12k requests per second at peak, p99 under 40 ms.
- Introduced idempotency keys across the payments API; duplicate charges fell to zero.
- On-call lead for the ledger; cut pages by 60% by fixing alert noise and two retry storms.

Northwind Commerce — Backend Engineer, 2017–2021
- Built the order pipeline on Kafka; cut p99 latency from 900 ms to 180 ms.
- Moved batch jobs to Kubernetes CronJobs; saved 30% on compute.
- Wrote the team's testing guide: contract tests between services, property tests for pricing.

Skills
Go, Postgres, Kafka, Redis, Kubernetes, AWS (RDS, SQS, ECS), Terraform, gRPC, OpenTelemetry.

Education
BSc Computer Science, University of Porto, 2016.";

const NOTES: &str = "Project notes — payments migration

Why: MySQL replication lag caused settlement mismatches at month end. We needed serializable transactions for the ledger and better tooling.

Plan: shadow schema in Postgres, dual writes behind a flag, a reconciler comparing balances per account every hour, then cut reads over account by account.

Risks: write amplification during dual writes (we batched), clock skew in timestamps (we switched to logical sequence numbers), and long-running migrations locking tables (we used online index builds).

Results: zero downtime, two weeks of dual writes, one rollback rehearsal, 0 balance mismatches after cut-over. Settlement job time dropped from 3 hours to 25 minutes.

Lessons: rehearse the rollback, make the reconciler the source of truth during the move, and communicate cut-over windows to finance early.";

const JD: &str = "Backend Engineer, Payments — Acme

About the team
We move money for millions of customers every day. The payments platform team owns the ledger, settlement and payouts.

What you'll do
- Own payments services in Go and Postgres at about 40k requests per second.
- Design for correctness first: idempotency, exactly-once processing, reconciliation.
- Be on-call for the ledger and improve its reliability.
- Work closely with product and finance on the roadmap.

What we're looking for
- 5+ years of backend experience, including distributed systems.
- Strong SQL and data modelling; Postgres experience is a plus.
- Experience with event streaming (Kafka or similar).
- AWS and infrastructure as code (Terraform).
- Clear written communication.

Benefits
Remote-friendly, learning budget, and a great team.";

/// GPT-6 Luna list prices, USD per 1M tokens (developers.openai.com pricing,
/// standard tier, read 2026-11-30).
const IN: f64 = 0.10;
const CACHED: f64 = 0.01;
const WRITE: f64 = 0.125;
const OUT: f64 = 0.50;

fn usd(tokens: f64, per_m: f64) -> f64 {
    tokens * per_m / 1_000_000.0
}

fn main() {
    let store = Store::memory().unwrap();
    let p = profiles::create(&store, "Alex Morgan").unwrap();
    let cv = documents::add(
        &store,
        p.id,
        "Alex Morgan — résumé 2026",
        &parse_bytes(DocKind::Txt, RESUME.as_bytes()).unwrap(),
    )
    .unwrap();
    profiles::set_resume(&store, p.id, Some(cv.id)).unwrap();
    let notes = documents::add(
        &store,
        p.id,
        "Project notes — payments migration",
        &parse_bytes(DocKind::Txt, NOTES.as_bytes()).unwrap(),
    )
    .unwrap();
    let t = std::time::Instant::now();
    let g = Grounding::build(&store, p.id, &[cv.id, notes.id], JD).unwrap();
    let build_ms = t.elapsed().as_secs_f64() * 1000.0;
    let ctx = SessionContext {
        name: "Alex Morgan".into(),
        kind: SessionKind::Interview,
        mode: SetupMode::Quick,
        scenario: Scenario::SoftwareEngineering,
        custom_prompt: String::new(),
        company: "Acme".into(),
        position: "Backend Engineer, Payments".into(),
        meeting_title: String::new(),
        profile_summary: g.profile_summary.clone(),
        role_requirements: g.role_requirements.clone(),
        settings: Settings::default(),
    };
    let system = ctx.system_prompt();
    let prefix = est(&system) as f64;
    let questions = fixture().prepared;
    // Query time over the fixture's 30 questions, many rounds.
    let t = std::time::Instant::now();
    let rounds = 200;
    for _ in 0..rounds {
        for q in &questions {
            let _ = g.for_question(q);
        }
    }
    let query_us = t.elapsed().as_secs_f64() * 1e6 / (rounds * questions.len()) as f64;

    // Per-answer user prompts (sources + question), as generation builds them.
    let users: Vec<f64> = questions
        .iter()
        .map(|q| {
            let given: Vec<PromptSource> = g.for_question(q).iter().map(|p| p.prompt_source()).collect();
            est(&prompts::prepared_answer_prompt(q, &given)) as f64
        })
        .collect();
    let user_avg = users.iter().sum::<f64>() / users.len() as f64;
    let bg: Vec<PromptSource> = [g.summary_source.as_ref(), g.requirements_source.as_ref()]
        .into_iter()
        .flatten()
        .map(|p| p.prompt_source())
        .collect();
    let (qs_sys, qs_user) = prompts::prepared_questions_prompt(&ctx, SET_SIZE, &bg);
    let step1_in = (est(&qs_sys) + est(&qs_user)) as f64;
    let step1_out = 30.0 * 15.0; // ~11 words a question
    let n = SET_SIZE as f64;
    // A Short answer is about 60 words (~85 tokens); the cap is 220.
    let ans_out_typ = 85.0;
    let ans_out_cap = prompts::max_output_tokens(Settings::default().response_length) as f64;
    let ans_in = prefix + user_avg;
    let set_in = step1_in + n * ans_in;
    let set_out_typ = step1_out + n * ans_out_typ;
    let set_out_cap = prompts::prepared_questions_max_tokens(SET_SIZE) as f64 + n * ans_out_cap;
    let cacheable = prefix >= 1024.0;
    let no_cache_typ = usd(set_in, IN) + usd(set_out_typ, OUT);
    let no_cache_cap = usd(set_in, IN) + usd(set_out_cap, OUT);
    // With the cache: the first answer writes the prefix (1.25×), the other
    // 29 read it at the cached rate; everything else is normal input.
    let with_cache = |out: f64| {
        if !cacheable {
            return usd(set_in, IN) + usd(out, OUT);
        }
        usd(step1_in, IN) + usd(prefix, WRITE) + usd((n - 1.0) * prefix, CACHED) + usd(n * user_avg, IN) + usd(out, OUT)
    };

    println!("# M5 sizes and costs (estimates)\n");
    println!("Made-up profile: a 1,700-character résumé, 1,000-character project notes and a 1,000-character job description. Software engineering scenario, default Settings (Short, Bullet points, English, GPT-6 Luna). Tokens are estimated at four characters a token; the provider's usage gives real counts at run time.\n");
    println!("## The fixed prefix (system prompt)\n");
    println!(
        "- Profile summary {} characters, role requirements {} characters (budgets {} and {}).",
        g.profile_summary.chars().count(),
        g.role_requirements.chars().count(),
        bc_core::grounding::SUMMARY_CHARS,
        bc_core::grounding::REQUIREMENTS_CHARS
    );
    println!(
        "- System prompt: {} characters, about **{prefix:.0} tokens** — {} OpenAI's 1,024-token cache threshold (GPT-5.6 and later).",
        system.chars().count(),
        if cacheable { "over" } else { "UNDER" }
    );
    println!("\n## The index\n");
    println!(
        "- {} passages from 2 documents and the JD (requirement lines excluded: they are in the prefix). Build: {build_ms:.2} ms (including the store reads). Query: {query_us:.1} µs on average over the 30 fixture questions.",
        g.passages.len()
    );
    println!("- Per-question user prompt (sources + question): about {user_avg:.0} tokens on average.");
    println!("\n## A prepared set (30 questions and answers)\n");
    println!("| | Input tokens | Output tokens | Without cache | With cache |\n| --- | --- | --- | --- | --- |");
    println!(
        "| Step 1, the questions | {step1_in:.0} | ~{step1_out:.0} | ${:.4} | ${:.4} |",
        usd(step1_in, IN) + usd(step1_out, OUT),
        usd(step1_in, IN) + usd(step1_out, OUT)
    );
    println!(
        "| 30 answers, typical (~{ans_out_typ:.0} out each) | {:.0} | {:.0} | ${:.4} | ${:.4} |",
        n * ans_in,
        n * ans_out_typ,
        usd(n * ans_in, IN) + usd(n * ans_out_typ, OUT),
        with_cache(step1_out + n * ans_out_typ) - (usd(step1_in, IN) + usd(step1_out, OUT))
    );
    println!(
        "| **Whole set, typical** | **{set_in:.0}** | **{set_out_typ:.0}** | **${no_cache_typ:.4}** | **${:.4}** |",
        with_cache(set_out_typ)
    );
    println!(
        "| Whole set, every answer at its output cap | {set_in:.0} | {set_out_cap:.0} | ${no_cache_cap:.4} | ${:.4} |",
        with_cache(set_out_cap)
    );
    println!(
        "\nThe token cap per set is **{TOKEN_CAP}** (input + output). A typical set uses about {:.0}, and a worst case about {:.0}, so the cap stops only a runaway. At the cap, the most a set can cost is about ${:.3}.",
        set_in + set_out_typ,
        set_in + set_out_cap,
        usd(TOKEN_CAP as f64 * 0.9, IN) + usd(TOKEN_CAP as f64 * 0.1, OUT)
    );
    println!("\n## One live answer\n");
    println!(
        "- About {ans_in:.0} input and ~{ans_out_typ:.0} output tokens: ${:.5} without the cache, ${:.5} with it (prefix cached).",
        usd(ans_in, IN) + usd(ans_out_typ, OUT),
        if cacheable { usd(prefix, CACHED) + usd(user_avg, IN) + usd(ans_out_typ, OUT) } else { usd(ans_in, IN) + usd(ans_out_typ, OUT) }
    );
    println!("- A cancelled speculative request costs its input (about {ans_in:.0} tokens) plus whatever had streamed: under $0.0001 each.");
    println!("\nPrices: GPT-6 Luna standard tier, per 1M tokens: input ${IN:.2}, cached input ${CACHED:.2}, cache write (30 min) ${WRITE:.3}, output ${OUT:.2}.");
}
