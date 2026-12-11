# The test modules of a tree, shared by scripts/check_io_census.sh and
# scripts/check_ambient_origin.sh: read with `jq -n` from an ast-grep
# `--json=stream` scan holding the census-mod, census-test-mod and
# census-mod-path hits, it prints `{"<module path without .rs>": true}` for
# each module that is test code. Test code is the module an outline
# `#[cfg(test)] mod x;` names (x.rs, x/mod.rs and everything under x/). A
# file's name alone (`tests_util.rs`) marks nothing.
def folders: split("/") | range(1; length) as $i | .[0:$i] | join("/");
[inputs | select(.ruleId | startswith("census-")) | .file |= gsub("\\\\"; "/")] as $all
# `#[path = "x.rs"]` lines per file: the next outline module after it takes it.
| ([$all[] | select(.ruleId == "census-mod-path")
    | {file, line: .range.end.line, path: (.text | capture("\"(?<p>[^\"]+)\"").p)}]) as $paths
# Each outline module: the file stem or folder it names, and whether it is
# under a test attribute itself.
| [$all[] | select(.ruleId == "census-test-mod" or .ruleId == "census-mod")
    | .file as $f | .range.start.line as $l
    | ([$paths[] | select(.file == $f and .line < $l and .line >= $l - 8)] | last) as $p
    | (.text | capture("mod\\s+(?<m>[A-Za-z_][A-Za-z0-9_]*)\\s*;").m) as $m
    | {file: $f, test: (.ruleId == "census-test-mod"),
       target: (if $p then ($f | sub("/[^/]*$"; "")) + "/" + ($p.path | sub("\\.rs$"; ""))
                elif ($f | test("(^|/)(mod|lib|main)\\.rs$")) then ($f | sub("/[^/]*$"; "")) + "/" + $m
                else ($f | sub("\\.rs$"; "")) + "/" + $m end)}] as $mods
# A module is test code when it is under a test attribute or declared in a
# file that is test code (a module of a test module), to a fixed point.
| def covered($set): . as $f | any(($f | sub("\\.rs$"; "")), ($f | folders); $set[.]);
  def grow($set):
    ([$mods[] | select(.test or (.file | covered($set))) | {key: .target, value: true}] | from_entries) as $next
    | if ($next | length) == ($set | length) then $set else grow($next) end;
  grow({}) as $test
# A file that a production `mod` also reaches is production
# (`mod prod;` beside `#[cfg(test)] #[path = "prod.rs"] mod t;`).
| ([$mods[] | select((.test | not) and ((.file | covered($test)) | not)) | {key: .target, value: true}] | from_entries) as $prod
| $test | with_entries(select($prod[.key] | not))
