import { createContext, useContext } from "react";

// Whether the window shows its advanced views, such as a proposal's transcript (Settings, then
// Advanced). False while the status loads, so nothing advanced flashes in before it is known.
export const AdvancedContext = createContext(false);

// The advanced setting, for any component in the window, however deep: a proposal's card is
// shown in To review, Writing, the feed and a chat alike.
export function useAdvanced(): boolean {
	return useContext(AdvancedContext);
}
