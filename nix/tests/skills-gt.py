# Every `gt` command the built-in skills show exists in the pinned gt: its subcommand path, each flag and each --json field is in its --help.
# Usage: skills-gt.py <skills dir>, with `gt` on PATH.
import pathlib, re, subprocess, sys

errors, seen = [], 0
for f in sorted(pathlib.Path(sys.argv[1]).rglob("*.md")):
    for line in f.read_text().splitlines():
        line = re.sub(r"'[^']*'|\"[^\"]*\"", "Q", line)  # quoted text is data
        for seg in re.findall(r"(?:^|[\s`(])(gt [^`|&)]*)", line):
            words = seg.split()[1:]
            path = []
            for w in words[:3]:
                if not re.fullmatch(r"[a-z][a-z-]*", w):
                    break
                path.append(w)
            # cobra prints the parent's help for an unknown subcommand and exits 0, so the usage line must name the whole path
            help_ = subprocess.run(["gt", *path, "--help"], capture_output=True, text=True).stdout
            while path and not re.search(rf"^\s+gt {' '.join(path)}\b", help_, re.M):
                errors.append(f"{f.name}: no such command `gt {' '.join(path)}` in: {seg}")
                path = []
            seen += 1
            for flag in re.findall(r"(?<=\s)--[a-z][a-z-]*", seg):
                if not re.search(rf"{flag}(?![\w-])", help_):
                    errors.append(f"{f.name}: `gt {' '.join(path)}` has no {flag} in: {seg}")
            for fields in re.findall(r"--json (\S+)", seg):
                for field in fields.split(","):
                    if not re.search(rf"\b{field}\b", help_.split("JSON FIELDS")[-1]):
                        errors.append(f"{f.name}: `gt {' '.join(path)}` has no JSON field {field} in: {seg}")
assert seen >= 8, f"only {seen} gt commands found: the extraction is broken"
sys.exit("\n".join(errors) or None)
