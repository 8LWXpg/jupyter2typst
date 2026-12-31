# Typst `sym` / `emoji` migration (2024 to 2026-12-31, target: Typst 0.15.1)

## Agent instructions
1. Names match as `x`, `#sym.x`, `sym.x` (math and code). Emoji entries use `emoji.x`.
2. Replace only symbol references. Skip strings, raw blocks, comments, labels and user-defined variables with the same name.
3. Match whole dotted names, longest first. Modifier order is free in Typst (`paren.l.double` = `paren.double.l`).
4. `old.* -> new.*` means keep all other modifiers.
5. `REVIEW` entries need the listed condition checked. Never apply them blindly.
6. Compile afterwards and fix remaining warnings and errors.

## Rename (safe)
Format: `old -> new  # version that deprecated, renamed or removed it`

```text
# removed by 0.15: paired delimiters
paren.double.*      -> paren.stroked.*      # 0.14
brace.double.*      -> brace.stroked.*      # 0.14
bracket.double.*    -> bracket.stroked.*    # 0.14
shell.double.*      -> shell.stroked.*      # 0.14
angle.l             -> chevron.l            # 0.14
angle.l.curly       -> chevron.l.curly      # 0.14
angle.l.dot         -> chevron.l.dot        # 0.14
angle.l.double      -> chevron.l.double     # 0.14
angle.r             -> chevron.r            # 0.14
angle.r.curly       -> chevron.r.curly      # 0.14
angle.r.dot         -> chevron.r.dot        # 0.14
angle.r.double      -> chevron.r.double     # 0.14
quote.angle.*       -> quote.chevron.*      # 0.14

# removed by 0.15: circled operators
plus.circle.*       -> plus.o.*             # 0.14
minus.circle        -> minus.o              # 0.14
times.circle.*      -> times.o.*            # 0.14
div.circle          -> div.o                # 0.14
dot.circle.*        -> dot.o.*              # 0.14
eq.circle           -> eq.o                 # 0.14
gt.circle           -> gt.o                 # 0.14
lt.circle           -> lt.o                 # 0.14
bar.v.circle        -> bar.v.o              # 0.14
backslash.circle    -> backslash.o          # 0.14
dash.circle         -> dash.o               # 0.14
parallel.circle     -> parallel.o           # 0.14
perp.circle         -> perp.o               # 0.14
circle.nested       -> compose.o            # 0.14

# removed by 0.15: other
sect.*              -> inter.*              # 0.13
integral.sect       -> integral.inter       # 0.13
diff                -> partial              # 0.14
angle.oblique       -> angle.obtuse         # 0.14
angle.right.sq      -> angle.right.square   # 0.14
angle.spheric.top   -> angle.spheric.t      # 0.14
planck.reduce       -> planck               # 0.14
alef                -> aleph                # 0.14
bet                 -> beth                 # 0.14
gimmel              -> gimel                # 0.14
dalet               -> daleth               # 0.14

# deprecated in 0.15 (still compile)
gt.tri.*            -> gt.closed.*          # 0.15
lt.tri.*            -> lt.closed.*          # 0.15
join.*              -> bowtie.big.*         # 0.15
tack.r.double.not   -> tack.rr.not          # 0.15
tack.r.double       -> tack.rr              # 0.15
tack.l.double       -> tack.ll              # 0.15
tack.t.double       -> tack.tt              # 0.15
tack.b.double       -> tack.bb              # 0.15

# removed in 0.13
ohm.inv             -> Omega.inv
ohm                 -> Omega

# renamed or removed in 0.12
turtle.*            -> shell.*
notes.*             -> note.*
ballot.x            -> ballot.cross
servicemark         -> trademark.service
lt.curly            -> prec
gt.curly            -> succ
emoji.face.tired    -> emoji.face.distress
```

## Replace with a literal
```text
ast.small     -> ﹡  (\u{fe61})
plus.small    -> ﹢  (\u{fe62})
eq.small      -> ﹦  (\u{fe66})
gt.small      -> ﹥  (\u{fe65})
lt.small      -> ﹤  (\u{fe64})
kai           -> ϗ  (\u{3d7})
Kai           -> Ϗ  (\u{3cf})
franc         -> ₣  (\u{20a3})
degree.c      -> math: upright(°C)   markup: °C
degree.f      -> math: upright(°F)   markup: °F
kelvin        -> math: upright(K)    markup: K
```

## REVIEW
```text
ast.circle   -> convolve.o | ast.op.o   # choose by meaning
shin         -> sha                     # only if Cyrillic sha is intended, else literal ש
prec.eq      -> prec.curly.eq           # only if source was written for Typst < 0.12
succ.eq      -> succ.curly.eq           # only if source was written for Typst < 0.12
```
Apply `prec.eq` / `succ.eq` at most once. Their names still exist, with a different glyph.

## Glyph changed, name unchanged (report, do not rewrite)
`prec.neq`, `succ.neq` (0.12), `triangle` (0.12), `angle.l.double`, `angle.r.double` (0.13, now under `chevron`), `angstrom` (0.13, then removed; use literal `Å`), `planck` (0.14), `peso` (0.14), `emoji.dancing.bunny`, `emoji.handholding` (0.14)

## Unreleased (do NOT apply for 0.15.1)
```text
prec.curly.eq.*   -> prec.eq.slant.*
succ.curly.eq.*   -> succ.eq.slant.*
spacebar          -> keyboard.space
```
`gt.tri`, `lt.tri`, `join` will be removed. `tack.{r,l,t,b}.double` will return with different glyphs.

Sources: typst/typst changelogs 0.11.0 to 0.15.1, typst/codex CHANGELOG and sym.txt.
