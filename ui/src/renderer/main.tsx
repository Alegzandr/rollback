import { createRoot } from 'react-dom/client';
import { App } from './App.tsx';

document.documentElement.lang = window.rollback.language;
createRoot(document.getElementById('root')!).render(<App />);
