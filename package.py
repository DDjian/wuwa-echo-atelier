"""Build-time only: verify pinned wheels and extract private CPU runtime and model files."""

import json
import hashlib, pathlib, urllib.request, zipfile, sys, concurrent.futures

P = pathlib.Path
wheels = [
    (
        "9a/a5/a1afd12a25901a7a6f47c88e21b8e490790ad08705f56988eff86f2afeee/onnxocr_ppocrv6-0.0.1-py3-none-any.whl",
        "0574fe622a0be6a1017bb04c3941ed5efd6740fd2388a6b8041a5acee882678d",
    ),
    (
        "c0/b4/569d298f9fc4d286c11c45e85d9ffa9e877af12ace98af8cab52396e8f46/onnxruntime-1.23.2-cp312-cp312-win_amd64.whl",
        "25de5214923ce941a3523739d34a520aac30f21e631de53bba9174dc9c004435",
    ),
    (
        "ef/88/9cc25d2bafe6bc0d4d3c1db3ade98196d5b355c0b273e6a5dc09c5d5d0d5/onnxruntime-1.23.2-cp312-cp312-manylinux_2_27_x86_64.manylinux_2_28_x86_64.whl",
        "0f9b4ae77f8e3c9bee50c27bc1beede83f786fe1d52e99ac85aa8d65a01e9b77",
    ),
]


def fetch(pair):
    url, digest = pair
    path = P(".tools") / P(url).name
    path.parent.mkdir(exist_ok=True)
    if not path.exists():
        urllib.request.urlretrieve(
            "https://files.pythonhosted.org/packages/" + url, path
        )
    if hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError(path)
    with zipfile.ZipFile(path) as z:
        for name in z.namelist():
            if "/ppocrv6/small/" in name or name.endswith(
                (
                    "onnxruntime.dll",
                    "libonnxruntime.so.1.23.2",
                    "onnxruntime/LICENSE",
                    "onnxruntime/ThirdPartyNotices.txt",
                )
            ):
                if name.endswith("/") or ("manylinux" in url and ".so." not in name):
                    continue
                out = (
                    P("models") / name.split("/small/")[-1]
                    if "/small/" in name
                    else P("models") / P(name).name
                )
                out.parent.mkdir(exist_ok=True, parents=True)
                out.write_bytes(z.read(name))
                print(out, flush=True)


with concurrent.futures.ThreadPoolExecutor(3) as pool:
    list(pool.map(fetch, wheels if "--linux" in sys.argv else wheels[:2]))
if "--bundle" in sys.argv:
    P("release").mkdir(exist_ok=True)
    version = json.loads(P("package.json").read_text(encoding="utf-8"))["version"]
    root = f"EchoAtelier-v{version}"
    archive = P("release") / f"{root}-windows-x64.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
        for file in ["LICENSE", "THIRD_PARTY_NOTICES.md", "LICENSE-OCR.txt"]:
            z.write(file, f"{root}/{file}")
        z.write("target/x86_64-pc-windows-msvc/release/EchoAtelier.exe", f"{root}/EchoAtelier.exe")
        for name in [
            "manifest.json",
            "LICENSE",
            "ThirdPartyNotices.txt",
            "ppocrv6_dict.txt",
            "onnxruntime.dll",
            "rec/rec.onnx",
            "rec/inference.yml",
            "det/det.onnx",
            "det/inference.yml",
        ]:
            z.write(P("models") / name, f"{root}/models/{name}")
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    archive.with_suffix(".zip.sha256").write_bytes(f"{digest}  {archive.name}\n".encode())
    print(archive, digest)
