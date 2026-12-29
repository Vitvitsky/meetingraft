"""Локальное распознавание WAV 16 кГц, один результат TSV на файл."""

import argparse
import io
import os
import sys
import wave
from pathlib import Path

os.environ.update(
    HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1", HF_HUB_DISABLE_TELEMETRY="1"
)
import torch

ROOT = Path(__file__).resolve().parent if "__file__" in globals() else Path.cwd()
sys.path.insert(0, str(ROOT))
from modeling_gigaam import GigaAMModel


def decode(model: GigaAMModel, pcm: torch.Tensor, live: bool) -> tuple[int, str]:
    if not live:
        encoded, lengths = model.model.forward(
            pcm.unsqueeze(0), torch.tensor([pcm.numel()])
        )
        return 0, model.decode(encoded, lengths)["e2e"][0]
    stream = model.create_stream(future_context_ms=160)
    text = ""
    cursor = first = 0
    for packet in pcm.split(1600):
        cursor += packet.numel()
        text += stream.transcribe_partial(packet)["e2e"].text
        if not first and text.strip():
            first = cursor // 16
    return first, text + stream.flush()["e2e"].text


def word_line(model: GigaAMModel, pcm: torch.Tensor) -> str:
    sizes = torch.tensor([pcm.numel()])
    encoded, lengths = model.model.forward(pcm.unsqueeze(0), sizes)
    _, words = model.model._decode(encoded, lengths, sizes, word_timestamps=True)[
        "e2e"
    ][0]
    fields = ["WORDS"]
    for word in words:
        text = " ".join(word.text.split())
        if text:
            midpoint = int((word.start + word.end) * 500)
            fields.extend((str(min(midpoint, (pcm.numel() - 1) // 16)), "0", text))
    return "\t".join(fields)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--words", action="store_true")
    parser.add_argument("--stream", action="store_true")
    parser.add_argument("--language", choices=["ru", "en"], default="ru")
    args = parser.parse_args()
    torch.set_num_threads(4)
    torch.set_num_interop_threads(1)
    torch.backends.mkldnn.enabled = False
    model = GigaAMModel.from_pretrained(
        str(ROOT), device="cpu", local_files_only=True
    ).eval()
    print("READY", flush=True)
    source = sys.stdin.buffer
    with torch.inference_mode():
        while header := source.read(8):
            size = int.from_bytes(header[4:], "little")
            if header[:4] != b"RIFF" or not 36 < size <= 960036:
                raise ValueError("Ожидается WAV до 30 секунд")
            with wave.open(io.BytesIO(header + source.read(size))) as clip:
                if clip.getparams()[:3] != (1, 2, 16000):
                    raise ValueError("Нужен моно PCM16, 16 кГц")
                data = bytearray(clip.readframes(clip.getnframes()))
            pcm = torch.frombuffer(data, dtype=torch.int16).float() / 32768
            if args.words:
                print(word_line(model, pcm), flush=True)
                continue
            first, text = decode(model, pcm, args.stream)
            print(first, " ".join(text.split()), sep="\t", flush=True)


if __name__ == "__main__":
    main()
