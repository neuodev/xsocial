import { useEffect, useState } from "react";

// The value once it has stopped changing for `ms` milliseconds: what was typed in a search box,
// asked of the native side once the typing pauses rather than at every key. The first value is
// settled from the start.
//
//   typing "j", "ja", "jan" 100 ms apart, ms 300 → "" until 300 ms after "jan", then "jan"
export function useSettled<T>(value: T, ms: number): T {
	const [settled, setSettled] = useState(value);
	useEffect(() => {
		const timer = setTimeout(() => setSettled(value), ms);
		return () => clearTimeout(timer);
	}, [value, ms]);
	return settled;
}
