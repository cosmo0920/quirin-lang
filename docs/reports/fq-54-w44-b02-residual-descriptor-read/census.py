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

"""FQ-54 source census: B02 one-call conditions whose residual names a
variable that may hold a tracked descriptor.

A lexical approximation of `DescriptorNames` (producer assignments, copies to
a fixed point, descriptor-kinded formals), `unconditional_call_span` and
`value_carries_descriptor`, run over a source tree.

Usage: census.py ROOT PRODUCERS(comma-separated) FORMAL_KINDS(JSON)
"""
import re, sys, os, json
root = sys.argv[1]
producers = set(sys.argv[2].split(','))
formal_kinds = json.loads(sys.argv[3])  # fn -> [param names]
TOK = re.compile(r'[A-Za-z_]\w*|0[xX][0-9a-fA-F]+|\d+\w*|->|&&|\|\||==|!=|<=|>=|<<|>>|\+\+|--|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\])*\'|\S')
KW = {'if','while','switch','for','return','sizeof','_Alignof','alignof','typeof','__typeof__','defined'}
def strip(src):
    src = re.sub(r'/\*.*?\*/', ' ', src, flags=re.S)
    src = re.sub(r'//[^\n]*', '', src)
    src = re.sub(r'^\s*#.*?(?<!\\)$', '', src, flags=re.M)
    return src
def bodies(toks):
    depth=0; start=None
    for i,t in enumerate(toks):
        if t=='{':
            if depth==0: start=i
            depth+=1
        elif t=='}':
            depth-=1
            if depth==0 and start is not None:
                # function name: identifier before the '(' group preceding '{'
                j=start-1; name=None
                if j>=0 and toks[j]==')':
                    d=0
                    while j>=0:
                        if toks[j]==')': d+=1
                        elif toks[j]=='(':
                            d-=1
                            if d==0: break
                        j-=1
                    if j>0: name=toks[j-1]
                yield name, toks[start+1:i], toks[j:start] if name else []
            if depth<0: depth=0
def names_of(body, fname, params):
    names=set()
    if fname in formal_kinds:
        names |= {p for p in formal_kinds[fname] if p in params}
    changed=True
    while changed:
        changed=False
        for i,t in enumerate(body):
            if t=='=' and i>0 and re.match(r'[A-Za-z_]\w*$',body[i-1]) and body[i-2:i-1]!=['.'] and body[i-2:i-1]!=['->'] and (i+1<len(body) and body[i+1]!='='):
                rhs=body[i+1:i+8]
                k=0
                if rhs and rhs[0]=='(':
                    try: k=rhs.index(')')+1
                    except ValueError: k=0
                if len(rhs)>k+1 and rhs[k] in producers and rhs[k+1]=='(' and body[i-1] not in names:
                    names.add(body[i-1]); changed=True
                elif len(rhs)>k+1 and rhs[k] in names and rhs[k+1] in (';',')') and body[i-1] not in names:
                    names.add(body[i-1]); changed=True
    return names
def span(c):
    if any(t in ('?',':','&&','||','++','--') for t in c): return None
    for i,t in enumerate(c):
        if t=='=' : return None
        if t in ('+=','-=','*=','/=','|=','&=','^=','%='): return None
    # compound assignments are tokenised as two tokens (e.g. '+','='): '=' covers them
    found=None
    for i in range(len(c)-1):
        if re.match(r'[A-Za-z_]\w*$',c[i]) and c[i+1]=='(':
            if c[i] in KW: return None
            d=0
            for j in range(i+1,len(c)):
                if c[j]=='(': d+=1
                elif c[j]==')':
                    d-=1
                    if d==0: break
            if found: return None
            found=(i,j+1)
    return found
def carries(res,names):
    for i,t in enumerate(res):
        if t in names and not (i>=1 and res[i-1] in ('.','->')): return t
    return None
hits=[]; spans_total=[]; fns_with_names=0
for dp,dn,fn in os.walk(root):
    if '/.git' in dp: continue
    for f in fn:
        if not f.endswith('.c'): continue
        p=os.path.join(dp,f)
        try: src=strip(open(p,errors='replace').read())
        except Exception: continue
        toks=TOK.findall(src)
        for fname,body,head in bodies(toks):
            params=set(t for t in head if re.match(r'[A-Za-z_]\w*$',t))
            names=names_of(body,fname,params)
            if not names: continue
            fns_with_names+=1
            for i,t in enumerate(body):
                if t in ('if','while','switch') and i+1<len(body) and body[i+1]=='(':
                    d=0
                    for j in range(i+1,len(body)):
                        if body[j]=='(': d+=1
                        elif body[j]==')':
                            d-=1
                            if d==0: break
                    c=body[i+2:j]
                    sp=span(c)
                    if not sp: continue
                    res=c[:sp[0]]+['0']+c[sp[1]:]
                    n=carries(res,names)
                    spans_total.append(1)
                    if n: hits.append((os.path.relpath(p,root),fname,t,' '.join(c),n))
print(json.dumps({"b02_shaped_conditions_in_those_functions":len(spans_total),"functions_with_descriptor_names":fns_with_names,"hits":hits},indent=1))
