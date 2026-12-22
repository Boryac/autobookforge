export const MAX_PROOF_TERMS = 40;

export function normalizeProofTerm(input: string): string | null {
  if (input.length > 96 || /[\p{Cc}\p{Cf}\p{Cs}\p{Zl}\p{Zp}]/u.test(input)) return null;
  const term = input.trim();
  const length = Array.from(term).length;
  return length >= 2 && length <= 48 ? term : null;
}

export function validProofTerms(terms: readonly string[]): boolean {
  return terms.length <= MAX_PROOF_TERMS && new Set(terms).size === terms.length
    && terms.every(term => normalizeProofTerm(term) === term);
}
