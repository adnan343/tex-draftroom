"""Submit a published TeX Draftroom release and prepare its Copr build sources."""

import argparse
import io
import json
import os
from pathlib import Path
import re
import tarfile
import time
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import HTTPRedirectHandler, Request, build_opener, urlopen


REPOSITORY = "adnan343/tex-draftroom"
GITHUB = f"https://api.github.com/repos/{REPOSITORY}"
COPR = "https://copr.fedorainfracloud.org"
PROJECT = f"{COPR}/coprs/{REPOSITORY}"
TAG = re.compile(r"ide-v([0-9]+\.[0-9]+\.[0-9]+)")
COMMIT = re.compile(r"[0-9a-f]{40}")
WEBHOOK = re.compile(
    rf"{re.escape(COPR)}/webhooks/custom/278200/"
    r"([a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12})/tex-draftroom/"
)
ACTIVE = {"pending", "importing", "waiting", "starting", "running"}


def get(url):
    with urlopen(Request(url, headers={"User-Agent": "TeX-Draftroom-Copr"}), timeout=30) as response:
        return response.read()


def published_release(tag):
    match = TAG.fullmatch(tag)
    if not match:
        raise ValueError("Use a release tag of the form ide-vX.Y.Z.")
    release = json.loads(get(f"{GITHUB}/releases/tags/{tag}"))
    if release["tag_name"] != tag or release["draft"] or release["prerelease"] or not release["published_at"]:
        raise ValueError(f"{tag} must be a published stable GitHub release.")
    commit = json.loads(get(f"{GITHUB}/commits/{tag}"))["sha"]
    if not COMMIT.fullmatch(commit):
        raise ValueError(f"GitHub returned an invalid commit for {tag}.")
    return match[1], commit


def prepare_sources(args):
    payload = json.loads(args.payload.read_text())
    version, commit = published_release(payload["tag"])
    if payload["commit"] != commit:
        raise ValueError("The published tag moved after the Copr build was submitted.")
    archive = get(f"https://codeload.github.com/{REPOSITORY}/tar.gz/{commit}")
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as source:
        manifest = source.extractfile(f"tex-draftroom-{commit}/ide/Cargo.toml").read().decode("utf-8")
        found = re.search(r'^version\s*=\s*"([^"]+)"', manifest, re.MULTILINE)
        if not found or found.group(1) != version:
            raise ValueError("The IDE version does not match its GitHub release tag.")
    spec = args.spec.read_text().replace("@VERSION@", version).replace("@COMMIT@", commit)
    args.output.mkdir(parents=True, exist_ok=True)
    (args.output / f"{commit}.tar.gz").write_bytes(archive)
    (args.output / "tex-draftroom.spec").write_text(spec)
    print(f"Prepared TeX Draftroom {version} from {commit}.")


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


def queue_build(url, tag, commit):
    request = Request(url, data=json.dumps({"tag": tag, "commit": commit}).encode(),
                      headers={"Content-Type": "application/json", "User-Agent": "TeX-Draftroom-Copr"})
    try:
        with build_opener(NoRedirect).open(request, timeout=30) as response:
            result = response.read(32).strip()
    except HTTPError as error:
        raise ValueError(f"Copr rejected the webhook request (HTTP {error.code}).") from None
    except URLError:
        raise ValueError("The Copr webhook could not be reached. Check for a build before retrying.") from None
    if not result.isdigit():
        raise ValueError("Copr did not return a build ID.")
    return int(result)


def existing_build(version):
    query = urlencode({"ownername": "adnan343", "projectname": "tex-draftroom",
                       "packagename": "tex-draftroom", "limit": 100})
    builds = json.loads(get(f"{COPR}/api_3/build/list?{query}"))["items"]
    return next((build["id"] for build in builds
                 if build["project_dirname"] == "tex-draftroom"
                 and (build.get("source_package") or {}).get("version") == f"{version}-1"
                 and build["state"] in ACTIVE | {"succeeded"}), None)


def wait_for_build(build_id, version):
    previous_state = None
    for attempt in range(90):
        try:
            build = json.loads(get(f"{COPR}/api_3/build/{build_id}"))
        except URLError:
            print("Copr status is temporarily unavailable.", flush=True)
        else:
            state = build["state"]
            if state != previous_state:
                print(f"Copr build {build_id}: {state}.", flush=True)
                previous_state = state
            if state == "succeeded":
                if build["source_package"]["version"] != f"{version}-1":
                    raise ValueError(f"Copr build {build_id} returned an unexpected package version.")
                return
            if state not in ACTIVE:
                raise ValueError(f"Copr build {build_id} ended in state {state}.")
        if attempt < 89:
            time.sleep(20)
    raise ValueError(f"Copr build {build_id} is still pending. Check its status before retrying.")


def submit(args):
    version, commit = published_release(args.tag)
    url = os.environ.get("COPR_WEBHOOK", "").strip()
    webhook = WEBHOOK.fullmatch(url)
    if not webhook:
        raise ValueError("Set COPR_WEBHOOK to the TeX Draftroom custom Copr webhook URL.")
    if args.test:
        run = os.environ["GITHUB_RUN_ID"]
        if not run.isdecimal():
            raise ValueError("The verification build needs a numeric GitHub Actions run ID.")
        url = f"{COPR}/webhooks/custom-dir/adnan343/tex-draftroom:pr:{run}/{webhook[1]}/tex-draftroom/"
        build_id = queue_build(url, args.tag, commit)
    else:
        build_id = existing_build(version) or queue_build(url, args.tag, commit)
    print(f"Copr build: {PROJECT}/build/{build_id}/", flush=True)
    wait_for_build(build_id, version)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    sources = commands.add_parser("sources")
    sources.add_argument("payload", type=Path)
    sources.add_argument("spec", type=Path)
    sources.add_argument("output", type=Path)
    sources.set_defaults(run=prepare_sources)
    submission = commands.add_parser("submit")
    submission.add_argument("tag")
    submission.add_argument("--test", action="store_true")
    submission.set_defaults(run=submit)
    args = parser.parse_args()
    try:
        args.run(args)
    except (ValueError, OSError, KeyError, TypeError, tarfile.TarError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
