import { PROJECT_STATUSES, type Project, type ProjectStatus } from "@/api";

// A run of the projects of one status, under its header, as the issues' are.
export type ProjectGroup = { status: ProjectStatus; projects: Project[] };

// The projects in runs of one status, in the lists' order (backlog first, canceled last); a
// status with none has no run. The projects come in that order already (the app's).
//
//   [Launch planned, Hiring backlog, Pricing planned] → backlog [Hiring], planned [Launch, Pricing]
export function grouped(projects: Project[]): ProjectGroup[] {
	return PROJECT_STATUSES.map((status) => ({
		status,
		projects: projects.filter((project) => project.status === status),
	})).filter((group) => group.projects.length > 0);
}

// How far a project's issues are, as a whole percent: done of all but the canceled, rounded down
// so 100% means every one done; 0 with none.
//
//   3 of 8 → 37 (37.5 down); 8 of 8 → 100; 0 of 0 → 0
export function percentOf({ done, total }: { done: number; total: number }): number {
	if (total === 0) return 0;
	return Math.floor((done / total) * 100);
}
