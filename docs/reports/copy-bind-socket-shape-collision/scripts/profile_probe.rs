// Route/verdict/emission probe for COPY-BIND-SOCKET-SHAPE-COLLISION.
// usage: probe <root> <list-file> <out-dir>
// For each listed path (relative to root), compile it alone through the
// library entry the CLI uses, and write one line to <out-dir>/summary.tsv:
//   path \t OK \t execution_profile \t result_profile \t c_len \t observation
//   path \t ERR \t diagnostics(Debug, joined)
// and the emitted C (if any) to <out-dir>/c/<path>.c, byte for byte.
use qcore_compiler::{CompileOptions, SourceFile, compile_files_with_filesystem_for_target};
use std::{fs, io::Write, path::Path};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let root = Path::new(&args[1]);
    let list = fs::read_to_string(&args[2]).unwrap();
    let out = Path::new(&args[3]).to_path_buf();
    fs::create_dir_all(out.join("c")).unwrap();
    let mut summary = fs::File::create(out.join("summary.tsv")).unwrap();
    std::env::set_current_dir(root).unwrap();
    for rel in list.lines().filter(|l| !l.is_empty()) {
        let source = match fs::read(rel) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) => {
                writeln!(summary, "{rel}\tIOERR\t{e}").unwrap();
                continue;
            }
        };
        let files = vec![SourceFile::new(rel.to_owned(), source)];
        let result = std::panic::catch_unwind(|| {
            compile_files_with_filesystem_for_target(&files, &CompileOptions::default(), None)
        });
        match result {
            Err(_) => writeln!(summary, "{rel}\tPANIC").unwrap(),
            Ok(Ok(module)) => {
                let c_len = module.c_source.as_ref().map_or(-1i64, |c| c.len() as i64);
                if let Some(c) = &module.c_source {
                    let p = out.join("c").join(format!("{rel}.c"));
                    fs::create_dir_all(p.parent().unwrap()).unwrap();
                    fs::write(p, c).unwrap();
                }
                let observation = module
                    .reference_observation
                    .as_ref()
                    .map(|o| format!("{o:?}"))
                    .unwrap_or_default()
                    .replace(['\n', '\t'], " ");
                writeln!(
                    summary,
                    "{rel}\tOK\t{:?}\t{:?}\t{c_len}\t{observation}",
                    module.execution_profile, module.result_profile
                )
                .unwrap();
            }
            Ok(Err(diags)) => {
                let text = diags
                    .iter()
                    .map(|d| format!("{d:?}"))
                    .collect::<Vec<_>>()
                    .join(" || ");
                writeln!(summary, "{rel}\tERR\t{}", text.replace(['\n', '\t'], " ")).unwrap();
            }
        }
    }
}
