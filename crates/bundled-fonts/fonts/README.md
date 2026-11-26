# Bundled fonts

Noto Serif (Regular, Italic, Bold, Bold Italic), version 2.015, © The Noto Project Authors,
https://github.com/notofonts/latin-greek-cyrillic. Licensed under the SIL Open Font
License 1.1; the full text is in `OFL.txt`.

The files are subsets of the original fonts, made with `pyftsubset` (fonttools). They keep
Latin (including extended and Vietnamese), Greek (including polytonic), Cyrillic,
punctuation, currency, letter-like symbols, number forms and mathematical operators.
Hinting and OpenType layout features were dropped: the renderer uses neither.

To rebuild them from the original files:

```
U="U+0020-007E,U+00A0-024F,U+02B0-036F,U+0370-03FF,U+0400-052F,U+1E00-1FFF,U+2000-206F,U+2070-209F,U+20A0-20BF,U+2100-218F,U+2190-21FF,U+2200-22FF,U+25A0-25FF,U+FB00-FB06,U+FEFF,U+FFFD"
for f in Regular Italic Bold BoldItalic; do
  pyftsubset NotoSerif-$f.ttf --unicodes="$U" --layout-features='' --no-hinting \
    --name-IDs='0,1,2,3,4,5,6,13,14' --notdef-outline --output-file=fonts/NotoSerif-$f.ttf
done
```

To use another typeface, replace the four files and their names in `src/lib.rs`.
