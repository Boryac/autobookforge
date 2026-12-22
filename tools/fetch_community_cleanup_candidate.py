"""Explicitly fetch one allowlisted public rule candidate; never install or activate it."""

import argparse
from hashlib import sha256
from http.client import HTTPException, HTTPSConnection
import json
from pathlib import Path
import re
import subprocess
import sys


HTTPS_RAW = "raw.githubusercontent.com"
PROVIDERS = {
    "tickmao": ("tickmao/Novel", "rules/legado/purify.json", HTTPS_RAW,
                "/tickmao/Novel/master/rules/legado/purify.json"),
    "aoaostar": ("aoaostar/legado", "sources/3f067eb2.json", "legado.aoaostar.com",
                 "/sources/3f067eb2.json"),
}
LIMIT = 1024 * 1024
RECEIPT_LIMIT = 8192
NETWORK_TIMEOUT = 8.0
SOCKET_TIMEOUT = 3.0
VERSION_RECEIPT = "autobookforge.community-rule-fetch.v1"
PIN = re.compile(r"[0-9a-f]{64}\Z")
COMMIT = re.compile(r"[0-9a-f]{40}\Z")


def endpoint(provider, version):
    if not isinstance(provider, str) or provider not in PROVIDERS or not isinstance(version, str):
        raise ValueError("choose a known public rule source")
    repo, filename, host, live = PROVIDERS[provider]
    if version == "live":
        return host, live
    if not COMMIT.fullmatch(version):
        raise ValueError("version must be live or a full lowercase commit ID")
    return HTTPS_RAW, f"/{repo}/{version}/{filename}"


def _download(provider, version, *, connect=HTTPSConnection):
    host, path = endpoint(provider, version)
    # http.client talks directly to this HTTPS origin; it has no redirect,
    # cookie jar, saved-auth or environment proxy lookup here.
    connection = connect(host, timeout=SOCKET_TIMEOUT)
    try:
        connection.request("GET", path, headers={"Accept": "application/json, text/plain",
                           "Accept-Encoding": "identity", "User-Agent": "AutoBookForge-local-rule-preflight/1"})
        reply = connection.getresponse()
        if reply.status != 200 or reply.getheader("Content-Encoding", "identity").strip().lower() != "identity":
            raise ValueError("public source did not return an unredirected identity-encoded response")
        length = reply.getheader("Content-Length")
        if length is not None and (not re.fullmatch(r"[0-9]{1,10}", length) or not 0 < int(length) <= LIMIT):
            raise ValueError("community response exceeds its byte bound")
        chunks, size = [], 0
        while True:
            chunk = reply.read(min(64 * 1024, LIMIT + 1 - size))
            if not chunk:
                break
            size += len(chunk)
            if size > LIMIT:
                raise ValueError("community response exceeds its byte bound")
            chunks.append(chunk)
        if not size or length is not None and size != int(length):
            raise ValueError("incomplete community response")
        return b"".join(chunks)
    finally:
        connection.close()


def _subprocess_fetch(provider, version):
    try:
        result = subprocess.run([sys.executable, "-I", "-S", "-B", str(Path(__file__).resolve()),
                                 "--network-worker", provider, version],
                                capture_output=True, check=False, timeout=NETWORK_TIMEOUT,
                                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    except subprocess.TimeoutExpired as error:
        raise ValueError("public source request timed out; no local candidate") from error
    if result.returncode != 0 or not 0 < len(result.stdout) <= LIMIT:
        raise ValueError("public source download failed or exceeded its bound")
    return result.stdout


def acquire(provider, version, *, expected=None, receipt=None, transport=None):
    from preflight_community_cleanup_rules import _decode, preflight

    host, path = endpoint(provider, version)
    if (expected is None) == (receipt is None):
        raise ValueError("supply one preselected SHA-256 or a retained source/version receipt")
    url = f"https://{host}{path}"
    if receipt is not None:
        if not 0 < len(receipt) <= RECEIPT_LIMIT:
            raise ValueError("version receipt exceeds its bound")
        prior = _decode(receipt)
        if (not isinstance(prior, dict) or prior.keys() != {"schema", "provider", "version", "url", "rules_sha256", "license_status"}
            or prior["schema"] != VERSION_RECEIPT or prior["provider"] != provider or prior["version"] != version
            or prior["url"] != url or prior["license_status"] != "independent-source-and-license-required"):
            raise ValueError("version receipt is not bound to this allowlisted source and version")
        expected = prior["rules_sha256"]
    if not isinstance(expected, str) or not PIN.fullmatch(expected):
        raise ValueError("expected SHA-256 must be lowercase hex")
    payload = (transport or _subprocess_fetch)(provider, version)
    if not isinstance(payload, bytes) or not 0 < len(payload) <= LIMIT:
        raise ValueError("community download outside byte bound")
    if sha256(payload).hexdigest() != expected:
        raise ValueError("remote bytes changed from the independently selected version; nothing written")
    inventory = preflight(payload, "legado")  # no publisher license or inferred attribution
    return payload, {"version_receipt": {"schema": VERSION_RECEIPT, "provider": provider, "version": version,
                                         "url": url, "rules_sha256": expected,
                                         "license_status": "independent-source-and-license-required"},
                     "inventory": inventory, "activated": 0, "rights_verified": False}


def main():
    from editorial_proposal import read_bounded, write_new

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("provider", choices=tuple(PROVIDERS))
    parser.add_argument("destination", type=Path)
    parser.add_argument("--version", default="live", help="live or exact full commit ID")
    pin = parser.add_mutually_exclusive_group(required=True)
    pin.add_argument("--sha256")
    pin.add_argument("--version-receipt", type=Path)
    args = parser.parse_args()
    try:
        if args.destination.suffix.lower() != ".json" or args.destination.as_posix().startswith("//"):
            raise ValueError("choose a fresh local JSON file")
        if args.destination.exists() or args.destination.is_symlink():
            raise ValueError("destination already exists")
        receipt = read_bounded(args.version_receipt, RECEIPT_LIMIT) if args.version_receipt else None
        data, report = acquire(args.provider, args.version, expected=args.sha256, receipt=receipt)
        write_new(args.destination, data)
        print(json.dumps(report, ensure_ascii=True, sort_keys=True, indent=2))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--network-worker":
        try:
            sys.stdout.buffer.write(_download(sys.argv[2], sys.argv[3]))
        except (OSError, ValueError, RuntimeError, HTTPException):
            raise SystemExit(1)
        raise SystemExit(0)
    raise SystemExit(main())
