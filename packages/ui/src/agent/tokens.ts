// A count of tokens as the chat says it, short: in thousands past 999, to one decimal, dropped
// when it is 0.
//
// | tokens  | said    |
// | ------- | ------- |
// | 950     | "950"   |
// | 6760    | "6.8k"  |
// | 26666   | "26.7k" |
// | 12000   | "12k"   |
// | 1250000 | "1.3m"  |
const SHORT = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

export function tokensOf(tokens: number): string {
	return SHORT.format(tokens).toLowerCase();
}
