import { startTransition, useOptimistic } from "react";

import { toastFailure } from "@/api";

/**
 * One setting as it shows, and changing it optimistically (AGENTS.md, React): the new value shows
 * at once, `save` asks the app for it (a refusal a toast), then `reload` loads the truth, which the
 * value shown holds out for; a refusal's reload puts back what is saved.
 *
 *   const [autoRun, change] = useSaved({ saved: status.autoRun, save: api.setAutoRun, reload });
 *   <Switch checked={autoRun} onChange={change} />
 *
 * | saved | change(true) | while the app answers | after the reload, saved | after a refusal |
 * | ----- | ------------ | --------------------- | ----------------------- | --------------- |
 * | false | asked        | true                  | true                    | false           |
 */
export function useSaved<T>({
	saved,
	save,
	reload,
}: {
	/** The value the app has saved, as last loaded. */
	saved: T;
	/** Asks the app to save a new value. */
	save: (value: T) => Promise<unknown>;
	/** Loads the screen again, settling once it has. */
	reload: () => Promise<void>;
}): [T, (value: T) => void] {
	const [shown, show] = useOptimistic(saved);

	/** Shows `value` at once, then holds it until the reload settles with what is true. */
	function change(value: T) {
		startTransition(async () => {
			show(value);
			await toastFailure(save(value));
			await reload();
		});
	}

	return [shown, change];
}
