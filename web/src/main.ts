// The page of the product.
import { startApp } from './app.ts';
import { serverBackend } from './backend.ts';
import { boot } from './boot.ts';

boot();
startApp(document.body, serverBackend());
