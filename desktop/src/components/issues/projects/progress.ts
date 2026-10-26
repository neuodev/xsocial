// How far a project's issues are, as a whole percent: done of all but the canceled, rounded down
// so 100% means every one done; 0 with none.
//
//   3 of 8 → 37 (37.5 down); 8 of 8 → 100; 0 of 0 → 0
export function percentOf({ done, total }: { done: number; total: number }): number {
	if (total === 0) return 0;
	return Math.floor((done / total) * 100);
}
