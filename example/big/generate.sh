#!/usr/bin/env bash
# A big program, made up, to see how building one goes: `som build example/big/program`.
#
#     example/big/generate.sh [FILES] [FUNCTIONS]
#
# writes FILES files of FUNCTIONS functions each to `program/`, and as many to the library it
# uses, `library/`: structs with methods, loops, lists and closures, every one of them called,
# so all of it's checked, lowered and compiled. 20 files of 14 functions by default, which takes
# about half a minute to build (a minute the first time, checking the library): it grows as
# the square of the program, for now.
set -euo pipefail

files=${1:-20}
functions=${2:-14}
here=$(cd "$(dirname "$0")" && pwd)
rm -rf "$here/program" "$here/library"
mkdir -p "$here/program" "$here/library"

# One file's worth of functions, `name` apart from the others: its types `pub` in the library,
# and its functions `pub` there too, or `mod` in the program, for `main` to call.
part() {
    local name=$1 visibility=$2 shared=$3
    echo "use som::io"
    echo
    for ((f = 0; f < functions; f++)); do
        local id="${name}_$f"
        cat <<EOF
${visibility}struct Point_$id {
    x: f64,
    y: f64,
    weight: u64,
}

impl Point_$id {
    ${visibility}fn new(x: f64, y: f64, weight: u64) -> Point_$id = Point_$id { x: x, y: y, weight: weight }

    ${visibility}fn length(&self) -> f64 = self.x * self.x + self.y * self.y

    ${visibility}fn moved(&self, by: f64) -> Point_$id = Point_$id::new(self.x + by, self.y - by, self.weight + 1)
}

${shared}fn work_$id(n: usize) -> u64 {
    let mut points: List<Point_$id> = List::empty()
    for i in 0..n {
        points.push(Point_$id::new(i as f64, (n - i) as f64, i as u64 * $f))
    }
    let mut total: u64 = 0
    let mut longest: f64 = 0.0
    for i in 0..points.len {
        let moved = points[i].moved(0.5)
        if moved.length() > longest {
            longest = moved.length()
        }
        total = total + moved.weight
        if total % 7 == $((f % 7)) {
            total = total + 3
        } else if total % 5 == 1 {
            total = total * 2 % 1000003
        }
    }
    let scale = (x: u64) => x * 31 + $f
    scale(total) + longest as u64
}

EOF
    done
}

for ((p = 0; p < files; p++)); do
    part "lib_$p" "pub " "pub " > "$here/library/part_$p.som"
    part "app_$p" "" "mod " > "$here/program/part_$p.som"
done

{
    echo "use som::io"
    echo "use library from \"../library\""
    echo
    echo "fn main() {"
    echo "    // Not known while compiling, so it's all worked out when it runs."
    echo "    let n = 8 + io::args().len"
    echo "    let mut total: u64 = 0"
    for ((p = 0; p < files; p++)); do
        for ((f = 0; f < functions; f++)); do
            echo "    total = total % 1000003 + work_app_${p}_$f(n) + library::work_lib_${p}_$f(n)"
        done
    done
    echo "    println(\"{total}\")"
    echo "}"
} > "$here/program/main.som"

lines=$(cat "$here"/program/*.som "$here"/library/*.som | wc -l)
echo "wrote $((files * 2)) files of $functions functions, $lines lines: som build $here/program"
