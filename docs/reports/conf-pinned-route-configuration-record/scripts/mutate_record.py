#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

"""Mutations of the record in pinned_route/configurations.rs; each must fail a unit test."""

import subprocess,re,sys
P='crates/qcore-audit/src/pinned_route/configurations.rs'
src=open(P).read()
M=[
('records-nothing','matches!(self, Self::KeepDeclared)','{ let _ = self; false }'),
('records-undeclared','matches!(self, Self::KeepDeclared)','matches!(self, Self::KeepDeclared | Self::KeepOnly)'),
('digest-of-first-record','sha256_hex(chosen.command.as_bytes())','sha256_hex(configurations[0].command.as_bytes())'),
('unrecorded-declaration-accepted','if !self.uses.iter().any(|used| used.declaration == index) {','if false && !self.uses.iter().any(|used| used.declaration == index) {'),
('count-of-matches','configurations: configurations.len(),','configurations: matched.len(),'),
('prefix-omitted','"object_prefix": entry.object_prefix,','"object_prefix": "",'),
('source-digest-omitted','source_sha256: Some(sha256_hex(text.as_bytes())),','source_sha256: None,'),
]
bad=0
try:
    for n,a,b in M:
        assert src.count(a)==1,(n,src.count(a))
        open(P,'w').write(src.replace(a,b))
        r=subprocess.run(['cargo','test','-p','qcore-audit','--lib','--','pinned_route::configurations','--test-threads','2'],capture_output=True,text=True)
        out=r.stdout+r.stderr
        failed=sorted(set(re.findall(r'^test (\S+) \.\.\. FAILED',out,re.M)))
        built='test result:' in out
        ok=built and r.returncode and failed; bad+=not ok
        print(n,'caught' if ok else 'SURVIVED/BUILD',[f.split('::')[-1] for f in failed],flush=True)
        if not built: print(out[-1500:])
finally:
    open(P,'w').write(src)
print('mutations',len(M),'not caught',bad); sys.exit(bool(bad))
