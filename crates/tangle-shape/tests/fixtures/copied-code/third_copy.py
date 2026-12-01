"""Known-bad input for tangle's copied-code tests (ported from seekless): this function is copied, on purpose, in the
other files of this directory. Never imported; `copied-code` must report the copies."""


def summarize_scores(scores: list[float], floor: float, ceiling: float) -> dict[str, float]:
    """Clamp each score into the band, then describe the clamped values."""
    clamped = [min(max(score, floor), ceiling) for score in scores]
    total = sum(clamped)
    count = len(clamped)
    mean = total / count if count else floor
    spread = max(clamped) - min(clamped) if clamped else floor
    above = sum(1 for score in clamped if score > mean)
    below = sum(1 for score in clamped if score < mean)
    return {
        "total": total,
        "count": float(count),
        "mean": mean,
        "spread": spread,
        "above": float(above),
        "below": float(below),
    }
