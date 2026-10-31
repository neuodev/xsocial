import { useEffect, useState } from "react";

// The value once it has stopped changing for `ms` milliseconds: what was typed in a search box,
// asked of the native side once the typing pauses rather than at every key. The first value is
// settled from the start. The window's and the panel's searches use it, and `Lookup`.
//
//   typing "j", "ja", "jan" 100 ms apart, ms 300 → "" until 300 ms after "jan", then "jan"
export function useSettled<T>(value: T, ms: number): T {
	const [settled, setSettled] = useState(value);

	// Each new value restarts the wait; only one left alone for `ms` is taken.
	useEffect(() => {
		const timer = setTimeout(() => setSettled(value), ms);
		return () => clearTimeout(timer);
	}, [value, ms]);
	return settled;
}
