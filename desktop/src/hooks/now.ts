import { useEffect, useState } from "react";

// The time now, in milliseconds since 1970, read again every `every` milliseconds: for what a
// screen says of how long ago something was, which must move on with no news to re-render it (a
// run's desktop gone quiet says nothing more, yet "Running since 22:26" must turn into "Not heard
// from since 22:41" two minutes after its last word).
export function useNow(every: number): number {
	const [now, setNow] = useState(() => Date.now());
	useEffect(() => {
		const timer = setInterval(() => setNow(Date.now()), every);
		return () => clearInterval(timer);
	}, [every]);
	return now;
}
