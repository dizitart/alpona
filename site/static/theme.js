// The light and dark switch. The page follows the system until someone picks the other one, which this browser remembers.
const dark = matchMedia('(prefers-color-scheme: dark)');
const system = () => (dark.matches ? 'dark' : 'light');
let chosen = null;
try { chosen = localStorage.getItem('theme'); } catch {}
const show = () => {
  const theme = chosen || system();
  document.documentElement.dataset.theme = theme;
  document.querySelector('.theme')?.setAttribute('aria-pressed', theme === 'dark');
};
show();
dark.addEventListener('change', show);
document.addEventListener('DOMContentLoaded', () => {
  const button = document.querySelector('.theme');
  button.hidden = false;
  show();
  button.addEventListener('click', () => {
    const next = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
    chosen = next === system() ? null : next;
    try { chosen ? localStorage.setItem('theme', chosen) : localStorage.removeItem('theme'); } catch {}
    show();
  });
});
