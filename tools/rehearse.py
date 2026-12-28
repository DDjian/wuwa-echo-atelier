"""Exercise signing with a temporary key and isolated map fixture."""
from pathlib import Path
import base64
import json
import shutil
import subprocess
import sys
import tempfile
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat

source = Path(sys.argv[1])
with tempfile.TemporaryDirectory() as temp:
    tmp = Path(temp)
    fixture = tmp/'map'
    for pattern in ('character/*/calc*.json', 'detail_json/char/*.json', 'detail_json/weapon/*.json',
                    'detail_json/sonata/*.json', 'detail_json/echo/*.json', 'sonata_id.json', 'limit.json'):
        for path in source.glob(pattern):
            target = fixture/path.relative_to(source)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)
    sample = next((fixture/'detail_json/sonata').glob('*.json'))
    obj = json.loads(sample.read_bytes())
    next(iter(obj['set'].values()))['desc'] += ' (fixture)'
    sample.write_text(json.dumps(obj))
    pair = Ed25519PrivateKey.generate()
    key, pub = tmp/'key.pem', tmp/'key.pub'
    key.touch(mode=0o600)
    key.write_bytes(pair.private_bytes(Encoding.PEM, PrivateFormat.PKCS8, NoEncryption()))
    pub.write_bytes(base64.b64encode(pair.public_key().public_bytes_raw()))
    out = tmp/'out'
    cmd = [sys.executable, Path(__file__).with_name('sync_data.py'), '--map', fixture,
           '--key', key, '--public-key', pub, '--publish-dir', out]
    subprocess.run(cmd, check=True)
    index = out/'manifest.json'
    first = index.stat().st_mtime_ns, index.read_bytes()
    subprocess.run(cmd, check=True)
    assert first == (index.stat().st_mtime_ns, index.read_bytes())
    assert len(list(out.glob('baseline-r*.json'))) == 1
    print('PASS: signed once; manifest unchanged on second sync')
