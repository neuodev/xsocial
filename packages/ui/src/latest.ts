import { type RefObject, useEffect, useRef } from "react";

// A ref that always holds the value of the latest render, for a callback made once (an observer,
// a `useCallback`, a listener) that must call what the component passes now, not what it passed
// when the callback was made, without being made again each time the value changes.
//
//   const latest = useLatest(onVisible);
//   useEffect(() => {
//     const observer = new IntersectionObserver(() => latest.current());
//     …
//   }, []);   // made once; still calls the onVisible of the latest render
//
// It is updated after each render, so read it in callbacks and effects, never while rendering.
export function useLatest<T>(value: T): RefObject<T> {
	const latest = useRef(value);
	useEffect(() => {
		latest.current = value;
	});
	return latest;
}
