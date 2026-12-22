"""Pure, opt-in watchdog policy candidate. Not wired to any process launcher."""
from __future__ import annotations

from dataclasses import dataclass
from typing import Callable, Protocol

GIB = 1024 ** 3
MIN_FREE = 8 * GIB
MAX_LOGICAL = 4 * GIB
MAX_ENTRIES = 100_000
FREE_RESERVE = 1 * GIB
LOGICAL_RESERVE = GIB // 2
POLL_INTERVAL = 1.0
MAX_TIMEOUT_SECONDS = 600


@dataclass(frozen=True)
class Sample:
    free_bytes: int
    logical_bytes: int
    entries: int


@dataclass(frozen=True)
class Outcome:
    reason: str
    child_code: int | None = None
    stop_attempted: bool = False
    stop_confirmed: bool = False
    last_sample: Sample | None = None
    post_sample: Sample | None = None


class OwnedJob(Protocol):
    """Adapter contract: no global handles. Every method must return within its budget."""

    def poll(self) -> int | None: ...
    def wait(self, seconds: float) -> None: ...
    def stop(self) -> bool:
        """Attempt to stop only this owned job; true means confirmed complete."""
        ...


def measure(read_sample: Callable[[], Sample]) -> Sample | None:
    try:
        sample = read_sample()
    except OSError:
        return None
    if not isinstance(sample, Sample):
        return None
    values = (sample.free_bytes, sample.logical_bytes, sample.entries)
    return sample if all(type(value) is int and value >= 0 for value in values) else None


def refusal(sample: Sample | None, *, reserve: bool) -> str | None:
    if sample is None:
        return "unreadable"
    if sample.entries > MAX_ENTRIES:
        return "entry_limit"
    if sample.free_bytes < MIN_FREE + (FREE_RESERVE if reserve else 0):
        return "low_free"
    if sample.logical_bytes >= MAX_LOGICAL - (LOGICAL_RESERVE if reserve else 0):
        return "logical_budget"
    return None


def supervise(
    owner: OwnedJob,
    read_sample: Callable[[], Sample],
    monotonic: Callable[[], float],
    *,
    timeout_seconds: int,
) -> Outcome:
    """Use a pre-admitted job and bounded sampler. This soft policy is not a byte cap.

    The caller, not this function, must assign a suspended child to an owned
    job before execution and ensure bounded waits, measurements and stop.
    """
    if type(timeout_seconds) is not int or not 1 <= timeout_seconds <= MAX_TIMEOUT_SECONDS:
        raise ValueError("timeout_seconds must be an integer from 1 through 600")
    deadline = monotonic() + timeout_seconds
    last = None
    for attempt in range(timeout_seconds + 1):
        child = owner.poll()
        if child is not None:
            post = measure(read_sample)
            reason = "child_failed" if child else refusal(post, reserve=False) or "completed"
            return Outcome(reason, child_code=child, last_sample=last, post_sample=post)

        if attempt == timeout_seconds or monotonic() >= deadline:
            reason = "timeout"
            break
        last = measure(read_sample)
        reason = refusal(last, reserve=True)
        if reason is not None:
            break
        remaining = deadline - monotonic()
        if remaining <= 0:
            reason = "timeout"
            break
        owner.wait(min(POLL_INTERVAL, remaining))

    try:
        stopped = owner.stop() is True
    except OSError:
        stopped = False
    return Outcome(reason, stop_attempted=True, stop_confirmed=stopped,
                   last_sample=last, post_sample=measure(read_sample) if stopped else None)
