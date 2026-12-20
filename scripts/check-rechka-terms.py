"""Локальная проверка одинаковых аудиофрагментов в русских и английских фразах."""

import argparse
import json
from pathlib import Path
import re
import statistics
import subprocess
import tempfile
import wave

TERMS = (
    "pull request", "SerpAPI", "OpenAI API", "GitHub", "ChatGPT",
    "Codex", "Claude", "MCP", "GLM", "TypeScript",
)


def synthesize(directory, voice, phrase):
    source = directory / "phrase.aiff"
    subprocess.run(["say", "-v", voice, "-o", source, phrase], check=True)
    return subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", source, "-ar", "16000", "-ac", "1",
        "-f", "s16le", "pipe:1",
    ])


def check(binary, path, samples, term):
    with wave.open(str(path), "wb") as out:
        out.setparams((1, 2, 16000, 0, "NONE", "not compressed"))
        out.writeframes(samples)
    data = json.loads(subprocess.check_output([
        binary, "--transcribe-file", path, "--repeat", "3", "--json",
    ], timeout=90))
    if "formatted_text" not in data:
        raise RuntimeError("Установите сборку с полем formatted_text")
    match = re.compile(r"(?<!\w)" + re.escape(term) + r"(?!\w)", re.I)
    return (
        bool(match.search(data["text"])),
        bool(match.search(data["formatted_text"])),
        statistics.median(data["transcribe_ms"]),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="/Applications/Rechka.app/Contents/MacOS/handy")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        directory = Path(work)
        prefixes = {
            "RU": synthesize(directory, "Milena", "Проверь, пожалуйста,"),
            "EN": synthesize(directory, "Samantha", "Please check"),
        }
        terms = {term: synthesize(directory, "Samantha", term) for term in TERMS}
        for lang, prefix in prefixes.items():
            results = {
                name: check(args.binary, directory / "test.wav",
                            prefix + bytes(3200) + audio, name)
                for name, audio in terms.items()
            }
            raw, final, timings = zip(*results.values())
            missed = [name for name, (_, ok, _) in results.items() if not ok]
            print(f"{lang} из {len(terms)} терминов распознано {sum(raw)}, "
                  f"после обработки {sum(final)}. Медиана {statistics.median(timings)} мс. "
                  f"Пропуски — {', '.join(missed) or 'нет'}", flush=True)


if __name__ == "__main__":
    main()
