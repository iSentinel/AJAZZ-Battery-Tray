// Decides whether the values in state.json are still current.
//
// "ajazz-linux tray" and "ajazz-linux daemon" write "valid_until"
// (seconds since 1970, UTC) on every poll. When the clock passes it,
// the program that writes the file has stopped (closed, crashed, or
// the computer was asleep), so the numbers are old and must not be
// shown as the current charge. Files written by older versions have no
// "valid_until" and always count as old.
//
// Kept in its own file so the same rule can be tested without Plasma
// (see linux/tests/test_plasma_freshness.py).

// True when `state` (the parsed state.json) is still current at
// `nowSeconds` (seconds since 1970, UTC).
export function isFresh(state, nowSeconds) {
    return state !== null && typeof state === "object"
        && typeof state.valid_until === "number"
        && nowSeconds <= state.valid_until
}
