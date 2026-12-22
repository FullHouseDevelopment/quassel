from pathlib import Path

p = Path(__file__).resolve().parent.parent / "src/engines/whisper_impl.rs"
legacy = Path(__file__).resolve().parents[3] / "legacy/quassel-0.2/src-tauri/src/commands.rs"
lines = p.read_text(encoding="utf-8").splitlines()
leg = legacy.read_text(encoding="utf-8").splitlines()

# Keep lines 0..558 (0-indexed 0..557) = up through prune fn
keep = lines[:558]

# Add inner transcribe from legacy
start = next(i for i, l in enumerate(leg) if l.startswith("async fn transcribe_audio_local_inner"))
depth = 0
inner = []
for j in range(start, len(leg)):
    line = leg[j]
    if "last_result" in line or "LastResult" in line:
        continue
    if "State<'_" in line:
        continue
    inner.append(line)
    depth += line.count("{") - line.count("}")
    if depth <= 0 and j > start:
        break

# Fix inner signature
inner[0] = "async fn transcribe_audio_local_inner("
# remove last_result param from signature lines
inner = [l for l in inner if "last_result" not in l and "State<'_" not in l]
# close signature - find line with ) -> Result after params
for i, l in enumerate(inner):
    if l.strip().startswith(") -> Result<String, String> {"):
        break
else:
    # replace broken param block
    inner = [inner[0], "    wav_path: String,", "    whisper_path: String,", 
             "    model_name: Option<String>,", "    language: Option<String>,", 
             ") -> Result<String, String> {"] + inner[1:]

tail_start = next(i for i, l in enumerate(lines) if l.startswith("fn emit_progress(sink: &dyn ProgressSink"))
keep.extend(inner)
keep.extend(lines[tail_start:])

out = "\n".join(keep) + "\n"
# remove AppHandle blocks
out_lines = []
skip = False
for line in out.splitlines():
    if "AppHandle" in line and "manage_whisper" not in line and "get_default" in line:
        skip = True
        continue
    if skip:
        if line.strip() == "}":
            skip = False
        continue
    if line.strip().startswith("pub(crate) fn resolve_whisper_path(app:"):
        continue
    if "managed_whisper_root(app:" in line:
        continue
    if line.strip() == "_app: AppHandle,":
        continue
    out_lines.append(line)

text = "\n".join(out_lines)
text = text.replace("download_and_install_whisper(window.clone()", "download_and_install_whisper(sink.clone()")
text = text.replace("download_whisper_model(window,", "download_whisper_model(sink,")

# remove duplicate broken manage_whisper (app: AppHandle version)
while "pub async fn manage_whisper(\n    app: AppHandle," in text or "pub async fn manage_whisper(\r\n    app: AppHandle," in text:
    idx = text.find("pub async fn manage_whisper(")
    if idx < 0:
        break
    if "app: AppHandle" not in text[idx:idx+200]:
        break
    end = text.find("\npub async fn manage_whisper(\n    data_root:", idx)
    if end < 0:
        end = text.find("\nfn emit_progress", idx)
    if end < 0:
        break
    text = text[:idx] + text[end+1:]

while "pub async fn transcribe_audio_local(\n    app: AppHandle" in text:
    idx = text.find("pub async fn transcribe_audio_local(\n    app: AppHandle")
    end = text.find("\npub async fn transcribe_audio_local(\n    data_root:", idx)
    if end < 0:
        text = text[:idx]
        break
    text = text[:idx] + text[end+1:]

p.write_text(text, encoding="utf-8")
print("cleaned", p, "lines", len(text.splitlines()))