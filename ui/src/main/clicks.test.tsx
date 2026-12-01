// The click-count targets (HANDOFF M2), counted on the real screens against
// the fake core: every click goes through `click()`, which counts it. Typing
// and pasting are not clicks.
//
// - Returning user: Home → live bar, setup prefilled: 2 clicks.
// - New user: launch → live bar: 4 clicks or fewer, plus typing the name and
//   pasting the key (résumé and company are optional).
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { fakeCore } from '../test/fakeCore';
import { resetFiles } from '../test/filesMock';
import { App } from './App';

vi.mock('./files', () => import('../test/filesMock'));

let clicks = 0;
async function click(el: Element) {
  clicks++;
  await userEvent.click(el);
}

beforeEach(() => {
  clicks = 0;
  resetFiles();
  window.history.replaceState(null, '', '#');
});

/** Report lines collected for results/M2.md. */
export const report: string[] = [];

describe('click counts', () => {
  it('returning user: Home → live bar in 2 clicks, with the sheet prefilled', async () => {
    const core = fakeCore({
      profiles: ['Alex Morgan'],
      sessions: [
        {
          kind: 'interview',
          setup: { kind: 'interview', mode: 'quick', scenario: 'software_engineering', custom_prompt: '', company: 'Acme', position: 'Backend Engineer', job_description: 'Go', documents: [] },
          title: 'Acme · Backend Engineer',
        },
      ],
    });
    render(<App />);
    await screen.findByText(/Last: Interview · Live/);
    await click(screen.getByRole('button', { name: 'Continue' }));
    // Prefilled from last time: nothing to type.
    expect(await screen.findByDisplayValue('Acme')).toBeInTheDocument();
    await click(screen.getByRole('button', { name: 'Start interview' }));
    await waitFor(() => expect(core.state.live).not.toBeNull());
    expect(core.last('session_start')).toMatchObject({ setup: { company: 'Acme', position: 'Backend Engineer' } });
    expect(clicks).toBe(2);
    console.info(`click count, returning user: ${clicks}`);
  });

  it('new user: launch → live bar in 4 clicks or fewer, plus the name and the key', async () => {
    const core = fakeCore();
    render(<App />);
    // The name field has the focus on launch: type, no click.
    const name = await screen.findByLabelText('Your name');
    expect(name).toHaveFocus();
    await userEvent.keyboard('Alex Morgan');
    // One click into the key field, then paste.
    await click(screen.getByLabelText('OpenAI API key'));
    await userEvent.paste('sk-test-not-a-real-key');
    await click(screen.getByRole('button', { name: 'Continue' }));
    await screen.findByRole('heading', { name: 'Start a session' });
    await click(screen.getByRole('button', { name: 'Continue' }));
    await click(await screen.findByRole('button', { name: 'Start interview' }));
    await waitFor(() => expect(core.state.live).not.toBeNull());
    expect(clicks).toBeLessThanOrEqual(4);
    expect(clicks).toBe(4);
    console.info(`click count, new user: ${clicks}`);
  });
});
