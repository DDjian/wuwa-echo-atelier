"""Build and sign local data. No network publication or service management."""
import argparse
import base64
import fcntl
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import load_pem_private_key

ROOT = Path(__file__).resolve().parents[1]


def encode(obj):
    return json.dumps(obj, separators=(',', ':'), ensure_ascii=False).encode()


def gate(candidate, test='', **extra):
    env = {k: v for k, v in os.environ.items() if not k.startswith('ECHO_')}
    env.update(ECHO_CANDIDATE=str(candidate), **extra)
    subprocess.run(['cargo', 'test', '--release', '--locked', '--offline', '-p',
                    'echo-core', '--lib', test], cwd=ROOT, env=env, check=True)


def sync(args, out, tmp):
    index = out/'manifest.json'
    previous = ROOT/'data/baseline.json'
    private = None
    if args.key:
        key = args.key.resolve(strict=True)
        if key.is_relative_to(ROOT) or key.is_relative_to(out) or key.stat().st_mode & 0o077:
            raise ValueError('key must be isolated outside repository and output, mode 0600')
        private = load_pem_private_key(key.read_bytes(), password=None)
        if not isinstance(private, Ed25519PrivateKey):
            raise ValueError('expected Ed25519')
        public = base64.b64encode(private.public_key().public_bytes_raw()).decode()
        if public != args.public_key.read_text().strip():
            raise ValueError('signing key does not match pinned public key')
    if index.exists():
        signed = json.loads(index.read_bytes())
        m = signed['manifest']
        if private is None:
            raise ValueError('supply key to verify previous publication')
        private.public_key().verify(base64.b64decode(signed['signature']), encode(m))
        if m['asset'] != f"baseline-r{int(m['revision'])}.json" or m['project'] != 'echo-atelier':
            raise ValueError('invalid asset')
        previous = out/m['asset']
        data = previous.read_bytes()
        if hashlib.sha256(data).hexdigest() != m['sha256'] or json.loads(data)['revision'] != m['revision']:
            raise ValueError('previous asset damaged')
    candidate = tmp/'candidate.json'
    for i in range(2):
        subprocess.run([sys.executable, ROOT/'data/build.py', args.map, '--previous', previous,
                        '--output', candidate], cwd=ROOT, check=True)
        data = candidate.read_bytes()
        rev = json.loads(data)['revision']
        if i and data != initial:
            raise ValueError('resource map changed during generation')
        initial = data
    if len(data) > 2097152:
        raise ValueError('asset exceeds 2 MiB')
    gate(candidate)
    if index.exists() and rev == m['revision']:
        if data != previous.read_bytes():
            raise ValueError('same revision with different bytes')
        print('unchanged: skip publication')
        return
    if args.dry_run:
        print('dry-run: validated', rev)
        return
    if private is None:
        raise ValueError('set WUWA_SIGNING_KEY or --key')
    asset = f'baseline-r{rev}.json'
    manifest = dict(project='echo-atelier', channel='stable', schema=1, revision=rev,
                    expiresAt=int(time.time())+365*86400, minAppVersion='0.1.0', asset=asset,
                    size=len(data), sha256=hashlib.sha256(data).hexdigest(), keyId='d1')
    signature = base64.b64encode(private.sign(encode(manifest))).decode()
    staged = tmp/'manifest.json'
    staged.write_bytes(encode(dict(manifest=manifest, signature=signature)))
    gate(candidate, 'candidate_integrity', ECHO_SIGNED_MANIFEST=str(staged), ECHO_TEST_PUBLIC=public)
    if (out/asset).exists() and (out/asset).read_bytes() != data:
        raise ValueError('refusing to overwrite a different immutable asset')
    candidate.replace(out/asset)
    staged.replace(index)
    print('signed', asset, manifest['sha256'])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--map', type=Path, default=os.getenv('WUWA_MAP'))
    parser.add_argument('--key', type=Path, default=os.getenv('WUWA_SIGNING_KEY'))
    parser.add_argument('--public-key', type=Path, default=ROOT/'core/src/release.pub')
    parser.add_argument('--publish-dir', type=Path, default=ROOT/'release/data')
    parser.add_argument('--dry-run', action='store_true')
    args = parser.parse_args()
    out = args.publish_dir.resolve()
    if not args.map or not args.map.is_dir() or out.is_relative_to(args.map.resolve()):
        parser.error('supply resource/map and a separate output directory')
    out.mkdir(parents=True, exist_ok=True)
    with (out/'.sync.lock').open('a') as lock, tempfile.TemporaryDirectory(dir=out) as tmp:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        sync(args, out, Path(tmp))


if __name__ == '__main__':
    main()
