"""Writes down what a release was made from and with, for everybody to read.
   python deploy/build_info.py <version> <commit> <folder with the release> <out.json>"""
import hashlib, json, os, pathlib, re, subprocess, sys

root = pathlib.Path(__file__).resolve().parent.parent
version, commit, folder, out = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3]), pathlib.Path(sys.argv[4])
sdk = pathlib.Path(os.environ.get("ANDROID_HOME") or pathlib.Path.home() / "AppData/Local/Android/Sdk")
java = pathlib.Path(os.environ.get("JAVA_HOME") or r"C:\Program Files\Android\Android Studio\jbr")


def run(*args):
    p = subprocess.run([str(a) for a in args], cwd=root, capture_output=True, text=True, encoding="utf-8", errors="replace")
    assert p.returncode == 0, p.stderr
    return p.stdout.strip() or p.stderr.strip()


def source(path):
    return subprocess.run(["git", "show", f"{commit}:{path}"], cwd=root, capture_output=True, check=True).stdout


def find(pattern, text):
    return re.search(pattern, text, re.S)[1]


newest = lambda p: max((d.name for d in p.iterdir()), key=lambda n: [int(x) for x in re.findall(r"\d+", n)])
lock = source("Cargo.lock")
locked = {m[1]: m[2] + (f" ({m[3]})" if m[3] else "") for m in re.finditer(r'name = "([^"]+)"\nversion = "([^"]+)"(?:\nsource = "git\+[^"]*?tag=([^"#&]+))?', lock.decode().replace("\r\n", "\n"))}
gradle = source("android/build.gradle.kts").decode()
files = {}
for f in sorted(folder.glob(f"Ghosting-{version}-*")):
    if f.suffix in (".exe", ".apk"):
        files[f.name] = {"size": f.stat().st_size, "sha256": hashlib.sha256(f.read_bytes()).hexdigest()}
assert len(files) == 2, files
apk = next(folder.glob(f"Ghosting-{version}-*.apk"))
certs = run(java / "bin/java.exe", "-jar", sdk / "build-tools" / newest(sdk / "build-tools") / "lib/apksigner.jar", "verify", "--print-certs", apk)
info = {
    "version": version,
    "source": f"https://github.com/sapph1rer/Ghosting/tree/{run('git', 'rev-parse', commit)}",
    "commit": run("git", "rev-parse", commit),
    "tree": run("git", "rev-parse", commit + "^{tree}"),
    "files": files,
    "android_certificate_sha256": find(r"SHA-256 digest: ([0-9a-f]{64})", certs),
    "cargo_lock_sha256": hashlib.sha256(lock).hexdigest(),
    "windows_rustflags": "-C target-feature=+crt-static --remap-path-prefix",
    "tools": {
        "rust": run("rustc", "-V"),
        "cargo": run("cargo", "-V"),
        "visual_c++": max(d.name for p in ("Program Files", "Program Files (x86)") for d in pathlib.Path(f"C:/{p}/Microsoft Visual Studio").glob("*/*/VC/Tools/MSVC/*")),
        "android_ndk": newest(sdk / "ndk"),
        "android_build_tools": newest(sdk / "build-tools"),
        "android_gradle_plugin": find(r'com\.android\.application"\) version "([^"]+)"', gradle),
        "kotlin": find(r'plugin\.compose"\) version "([^"]+)"', gradle),
        "gradle": find(r"gradle-([\d.]+)-bin", source("android/gradle/wrapper/gradle-wrapper.properties").decode()),
        "java": find(r'version "([^"]+)"', run(java / "bin/java.exe", "-version")),
        "inno_setup": "6",
    },
    "libraries": {n: locked[n] for n in ("libsignal-protocol", "vodozemac", "hpke", "aes-gcm", "argon2", "rustls", "arti-client", "libwebrtc", "eframe") if n in locked},
}
out.write_text(json.dumps(info, indent=2) + "\n", "utf-8", newline="\n")
