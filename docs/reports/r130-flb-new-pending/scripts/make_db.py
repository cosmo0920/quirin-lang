import json, sys, hashlib
src, out = sys.argv[1], sys.argv[2]
files = sys.argv[3:]
root = "/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source/"
d = json.load(open(src))
keep = [e for e in d if e["file"].startswith(root) and e["file"][len(root):] in files]
json.dump(keep, open(out, "w"), indent=1)
print(len(keep), hashlib.sha256(open(out, "rb").read()).hexdigest())
