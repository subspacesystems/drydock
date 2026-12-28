#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Subspace Systems

"""Decide whether main needs a macOS CI run, a re-run, or nothing."""

import datetime
import json
import os
import subprocess
import sys

NO_RUNNER_MARKERS = (
    "was not acquired by Runner",
    "lost communication with the server",
)


def fail(message):
    print(message, file=sys.stderr)
    sys.exit(1)


def gh(*args):
    try:
        result = subprocess.run(
            ["gh", *args], text=True, capture_output=True, check=False
        )
    except OSError as error:
        fail(f"gh failed: {error}")
    if result.returncode != 0:
        detail = result.stderr.strip() or result.stdout.strip()
        fail(f"gh {' '.join(args)} failed: {detail}")
    return result.stdout


def gh_api(path):
    return json.loads(gh("api", path))


def post(path, *args):
    gh("api", "--method", "POST", path, *args)


def parse_time(value):
    if value.endswith("Z"):
        value = value[:-1] + "+00:00"
    parsed = datetime.datetime.fromisoformat(value)
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=datetime.timezone.utc)
    return parsed.astimezone(datetime.timezone.utc)


def now_utc():
    raw = os.environ.get("RETRY_NOW")
    if raw:
        return parse_time(raw)
    return datetime.datetime.now(datetime.timezone.utc)


def job_got_no_runner(repo, job):
    steps = job.get("steps") or []
    if any(step.get("conclusion") == "failure" for step in steps):
        return False
    annotations = gh_api(f"{repo}/check-runs/{job['id']}/annotations")
    return any(
        any(marker in note.get("message", "") for marker in NO_RUNNER_MARKERS)
        for note in annotations
    )


def all_jobs_got_no_runner(repo, run_id):
    data = gh_api(f"{repo}/actions/runs/{run_id}/jobs?filter=latest&per_page=100")
    jobs = data.get("jobs") or []
    failed_jobs = [
        job
        for job in jobs
        if job.get("conclusion") not in ("success", "skipped")
    ]
    if not failed_jobs:
        return False
    return all(job_got_no_runner(repo, job) for job in failed_jobs)


def main():
    repository = os.environ.get("GITHUB_REPOSITORY")
    if not repository:
        fail("GITHUB_REPOSITORY is not set")
    repo = f"repos/{repository}"

    main_sha = gh_api(f"{repo}/commits/main")["sha"]
    data = gh_api(
        f"{repo}/actions/workflows/macos.yml/runs?branch=main&per_page=20"
    )
    runs = data.get("workflow_runs") or []

    for run in runs:
        if run.get("status") != "completed":
            print(f"nothing: run {run.get('id')} is {run.get('status')}")
            return

    newest = runs[0] if runs else None
    if newest is not None and newest.get("head_sha") == main_sha:
        conclusion = newest.get("conclusion")
        attempt = newest.get("run_attempt", 0)
        if conclusion not in ("failure", "cancelled"):
            print(f"nothing: newest run {newest.get('id')} concluded {conclusion}")
            return
        if attempt >= 5:
            print(
                f"nothing: newest run {newest.get('id')} already has {attempt} attempts"
            )
            return
        if not all_jobs_got_no_runner(repo, newest["id"]):
            print(
                f"nothing: newest run {newest.get('id')} did not fail only for lack of a runner"
            )
            return
        print(
            f"rerun: newest run {newest.get('id')} got no runner (attempt {attempt})"
        )
        post(f"{repo}/actions/runs/{newest['id']}/rerun")
        return

    if any(run.get("head_sha") == main_sha for run in runs):
        print("nothing: main already has a listed run")
        return

    if newest is None:
        print("dispatch: no macOS run yet")
        post(f"{repo}/actions/workflows/macos.yml/dispatches", "-f", "ref=main")
        return

    started = parse_time(newest["run_started_at"])
    if now_utc() - started > datetime.timedelta(hours=6):
        print("dispatch: main has not been tested for more than 6 hours")
        post(f"{repo}/actions/workflows/macos.yml/dispatches", "-f", "ref=main")
        return

    print(f"nothing: newest run started at {newest.get('run_started_at')}")


if __name__ == "__main__":
    main()
