"""Longest `if` / `else if` chain per file, by a small statement reader over tokens (preprocessor lines dropped)."""
import re, sys
sys.setrecursionlimit(100000)
TOK = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'|[A-Za-z_]\w*|\d\w*|.', re.S)

def tokens(text):
    text = re.sub(r'^[ \t]*#(?:[^\n]*\\\n)*[^\n]*', '', text, flags=re.M)
    return [t for t in TOK.findall(text) if not t.isspace() and not t.startswith(('//', '/*'))]

class R:
    def __init__(s, t): s.t = t; s.i = 0; s.best = 0
    def peek(s): return s.t[s.i] if s.i < len(s.t) else None
    def skip_parens(s):
        if s.peek() != '(': return
        d = 0
        while s.i < len(s.t):
            x = s.t[s.i]; s.i += 1
            if x == '(': d += 1
            elif x == ')':
                d -= 1
                if d == 0: return
    def stmt(s):
        x = s.peek()
        if x is None: return
        if x == '{':
            s.i += 1
            while s.peek() not in (None, '}'): s.stmt()
            s.i += 1; return
        if x == 'if':
            arms = 0
            while True:
                s.i += 1; s.skip_parens(); arms += 1; s.stmt()
                if s.peek() == 'else':
                    s.i += 1
                    if s.peek() == 'if': continue
                    s.stmt()
                break
            s.best = max(s.best, arms); return
        if x in ('while', 'for', 'switch'):
            s.i += 1; s.skip_parens(); s.stmt(); return
        if x == 'do':
            s.i += 1; s.stmt()
            if s.peek() == 'while': s.i += 1; s.skip_parens()
            if s.peek() == ';': s.i += 1
            return
        # anything else: to the next ';' or a '{' block at paren depth 0
        d = 0
        while s.i < len(s.t):
            y = s.t[s.i]
            if y in '([': d += 1
            elif y in ')]': d -= 1
            elif y == ';' and d == 0: s.i += 1; return
            elif y == '{' and d == 0:
                s.stmt();  # a body or an initializer
                continue
            elif y == '}' and d == 0: return
            s.i += 1

for p in sys.argv[1:]:
    try:
        text = open(p, encoding='utf-8', errors='replace').read()
    except OSError as error:
        print(f"unread {p}: {error}", file=sys.stderr)
        continue
    r = R(tokens(text))
    while r.peek() is not None:
        before = r.i; r.stmt()
        if r.i == before: r.i += 1
    print(r.best, p)
