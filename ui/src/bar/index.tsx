import { createRoot } from 'react-dom/client';
import '../styles/tokens.css';
import { Bar } from './Bar';

createRoot(document.getElementById('root')!).render(<Bar />);
