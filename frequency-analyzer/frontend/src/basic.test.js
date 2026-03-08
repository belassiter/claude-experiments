import { describe, it, expect } from 'vitest';
import { centsToY } from './utils.js';

describe('centsToY', () => {
  it('maps C (0 cents) slightly above the bottom', () => {
    const y = centsToY(0, 120);
    // fraction = 50 / 1200 = 1/24. 
    // y = 120 - 120/24 = 115.
    expect(y).toBeCloseTo(115);
  });

  it('maps C# (100 cents) higher up', () => {
    const y = centsToY(100, 120);
    // fraction = 150 / 1200 = 1/8. 
    // y = 120 - 15 = 105.
    expect(y).toBeCloseTo(105);
  });
});
