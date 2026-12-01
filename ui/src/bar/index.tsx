import { createRoot } from 'react-dom/client';
import '../styles/tokens.css';
import { invoke } from '../ipc';
import { Bar } from './Bar';

invoke('app_info')
  .then((i) => {
    if (i.theme) document.documentElement.dataset.theme = i.theme;
  })
  .catch(() => {});
createRoot(document.getElementById('root')!).render(<Bar />);
