//! Untrusted, standalone evidence-v2 ABI conformance provider.
//! Depends only on the published schemas and JSON; it never imports core replay.
use qcore_schemas::plugin::{
    ProposedEvidenceV2, ProposedVerdict, Reproducibility, VerificationRequestV2,
    VerificationResponseV2,
};
use qcore_schemas::witness::{
    ContractObservationRecord, ContractObservationWitness, NativeRunBinding, ObservedRun,
    SemanticWitness,
};
use std::collections::BTreeMap;
use std::io::{Read, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut prefix = [0u8; 4];
    std::io::stdin().read_exact(&mut prefix)?;
    let length = u32::from_be_bytes(prefix) as usize;
    if length > 1024 * 1024 {
        return Err("request frame too large".into());
    }
    let mut bytes = vec![0; length];
    std::io::stdin().read_exact(&mut bytes)?;
    let request: VerificationRequestV2 = serde_json::from_slice(&bytes)?;
    request.validate()?;
    // The regression harness pins the complete host-generated request bytes.
    let expected = std::fs::read("request.bin")?;
    if expected != [prefix.as_slice(), bytes.as_slice()].concat() {
        return Err("unexpected request".into());
    }
    std::fs::write("invoked", b"invoked")?;
    // `response-mode` selects a deliberately malformed answer for the
    // transport audits (card CONF-09, E02-F3). Absent, it answers honestly.
    let mode = std::fs::read_to_string("response-mode").unwrap_or_default();
    let mode = mode.trim();
    let forged = mode == "bad_postcondition";
    let response = VerificationResponseV2 {
        protocol_version: request.protocol_version,
        request_id: request.request_id,
        plugin_id: request.plugin_id,
        verdict: ProposedVerdict::Safe,
        diagnostics: vec![],
        taint: Default::default(),
        evidence: Some(ProposedEvidenceV2 {
            evidence_version: 2,
            unit: request.unit,
            capability: request.capability,
            coverage: request
                .obligations
                .iter()
                .map(|o| o.obligation_id.clone())
                .collect(),
            assumptions_used: request.assumptions,
            reproducibility: Reproducibility {
                provider_version: "0.1.0".into(),
                package_digest: "c".repeat(64),
                deterministic: true,
            },
            witness: SemanticWitness::ContractObservation(ContractObservationWitness {
                task_digest: request.task_digest,
                runs: vec![ObservedRun {
                    run_id: "fixture-run".into(),
                    binding: NativeRunBinding {
                        emitted_source_digest: "a".repeat(64),
                        executable_digest: "b".repeat(64),
                        compiler_invocation: "cc fixture.c".into(),
                        exit_status: 0,
                        seed_or_input: "size=4".into(),
                        profile: request.target.profile,
                        instrumentation_version: "fixture-v1".into(),
                    },
                    observations: vec![ContractObservationRecord {
                        function: "resize".into(),
                        hook: "resize".into(),
                        values: BTreeMap::from([
                            ("size".into(), 4),
                            ("live".into(), if forged { 0 } else { 1 }),
                        ]),
                    }],
                }],
            }),
        }),
    };
    let mut response = response;
    let flood = |response: &mut VerificationResponseV2, count: usize| {
        let evidence = response.evidence.as_mut().expect("honest evidence");
        for index in 0..count {
            evidence
                .coverage
                .insert(format!("observation_hooks:{index:024}"));
        }
    };
    match mode {
        "flooded_coverage" => flood(&mut response, 5_000),
        "oversized_payload" => flood(&mut response, 50_000),
        "empty_task_digest" => {
            if let Some(SemanticWitness::ContractObservation(witness)) = response
                .evidence
                .as_mut()
                .map(|evidence| &mut evidence.witness)
            {
                witness.task_digest = String::new();
            }
        }
        "runs_512" => {
            if let Some(SemanticWitness::ContractObservation(witness)) = response
                .evidence
                .as_mut()
                .map(|evidence| &mut evidence.witness)
            {
                let mut forged = witness.runs[0].clone();
                forged.observations[0].values.insert("live".into(), 0);
                let honest = witness.runs[0].clone();
                witness.runs = (0..511)
                    .map(|index| {
                        let mut run = honest.clone();
                        run.run_id = format!("fixture-run-{index}");
                        run
                    })
                    .collect();
                forged.run_id = "fixture-run-511".into();
                witness.runs.push(forged);
            }
        }
        _ => {}
    }
    let mut encoded = serde_json::to_vec(&response)?;
    match mode {
        "unknown_field" => {
            let mut value: serde_json::Value = serde_json::from_slice(&encoded)?;
            value["shadow"] = serde_json::Value::Bool(true);
            encoded = serde_json::to_vec(&value)?;
        }
        "not_json" => encoded = b"not a protocol frame".to_vec(),
        "no_output" => return Ok(()),
        "stderr_flood" => std::io::stderr().write_all(&vec![b'e'; 1024 * 1024])?,
        "timeout" => std::thread::sleep(std::time::Duration::from_secs(30)),
        _ => {}
    }
    let mut out = std::io::stdout();
    match mode {
        "oversized_header" => {
            out.write_all(&u32::MAX.to_be_bytes())?;
            out.write_all(&encoded[..16])?;
        }
        "truncated" => {
            out.write_all(&(encoded.len() as u32).to_be_bytes())?;
            out.write_all(&encoded[..encoded.len() / 2])?;
        }
        _ => {
            out.write_all(&(encoded.len() as u32).to_be_bytes())?;
            out.write_all(&encoded)?;
        }
    }
    match mode {
        "trailing_bytes" => out.write_all(b"x")?,
        "nonzero_exit" => {
            out.flush()?;
            std::process::exit(3);
        }
        _ => {}
    }
    Ok(())
}
