// The language that was picked, the copy buttons, the contents of the documentation, the films and what comes in.
{
  const remember = (name, value) => {
    try {
      localStorage[name] = value;
    } catch {}
  };
  document.querySelector('[data-language]').addEventListener('click', (event) => remember('language', event.currentTarget.dataset.language));

  for (const button of document.querySelectorAll('.copy')) {
    const label = button.textContent;
    button.addEventListener('click', async () => {
      const code = button.previousElementSibling;
      try {
        await navigator.clipboard.writeText(code.textContent);
        button.textContent = button.dataset.copied;
        setTimeout(() => (button.textContent = label), 2000);
      } catch {
        getSelection().selectAllChildren(code);
      }
    });
  }

  const links = [...document.querySelectorAll('.contents a')];
  if (links.length) {
    const sections = links.map((link) => document.querySelector(link.hash));
    const mark = () => {
      const passed = sections.findLastIndex((section) => section.getBoundingClientRect().top < innerHeight / 3);
      const end = scrollY + innerHeight >= document.documentElement.scrollHeight - 4;
      const here = end ? links.length - 1 : Math.max(0, passed);
      links.forEach((link, index) => link.classList.toggle('here', index === here));
    };
    addEventListener('scroll', mark, { passive: true });
    mark();
  }

  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;

  // The films only play while they are on the screen, and stay stopped once someone stopped them.
  for (const film of document.querySelectorAll('.film')) {
    const video = film.querySelector('video');
    const button = film.querySelector('.pause');
    let wanted = !still;
    const show = () => {
      film.classList.toggle('stopped', !wanted);
      button.setAttribute('aria-label', wanted ? button.dataset.pause : button.dataset.play);
    };
    let visible = false;
    const follow = () => {
      if (wanted && visible) video.play().catch(() => {});
      else video.pause();
    };
    button.addEventListener('click', () => {
      wanted = !wanted;
      show();
      follow();
    });
    new IntersectionObserver(([seen]) => {
      visible = seen.isIntersecting;
      follow();
    }, { threshold: 0.2 }).observe(film);
    show();
  }

  // The notches of a mouse wheel glide into each other. A trackpad, a finger and the keyboard, which
  // are already smooth or expected to be exact, keep the scrolling of the browser.
  if (!still) {
    const NOTCH = 80;
    const EASE_MS = 85;
    let goal = 0;
    let at = 0;
    let last = 0;
    const glide = (now) => {
      // Something else moves the page, such as a key or the scrollbar: it wins.
      if (!last || Math.abs(scrollY - at) > 2) return (last = 0);
      // The time of a frame can be before the wheel that asked for it: never a step back.
      at += (goal - at) * (1 - Math.exp(-Math.max(0, Math.min(50, now - last)) / EASE_MS));
      last = Math.max(last, now);
      const done = Math.abs(goal - at) < 0.5;
      scrollTo({ top: done ? goal : at, behavior: 'instant' });
      if (done) last = 0;
      else requestAnimationFrame(glide);
    };
    for (const other of ['keydown', 'pointerdown']) addEventListener(other, () => (last = 0));
    addEventListener('wheel', (event) => {
      const step = event.deltaMode === 1 ? event.deltaY * 40 : event.deltaY;
      if (event.ctrlKey || event.shiftKey || event.deltaX || event.deltaMode > 1 || Math.abs(step) < NOTCH) return;
      event.preventDefault();
      if (!last) goal = at = scrollY;
      goal = Math.max(0, Math.min(document.documentElement.scrollHeight - innerHeight, goal + step));
      if (last) return;
      last = performance.now();
      requestAnimationFrame(glide);
    }, { passive: false });
  }

  // What is below comes in when it is reached, and again after the page went back above it. On the way
  // up, everything is in its place. Without this script too.
  if (!still) {
    const LINE = 0.82;
    // Everything above the screen counts as reached, however fast the page jumps over it.
    const ABOVE = '100000px';
    const arrive = new IntersectionObserver((entries) => {
      for (const { isIntersecting, target } of entries) if (isIntersecting) target.classList.replace('waiting', 'seen');
    }, { rootMargin: `${ABOVE} 0px ${Math.round((LINE - 1) * 100)}% 0px` });
    const wait = (part) => {
      part.classList.remove('seen');
      part.classList.add('waiting');
    };
    const leave = new IntersectionObserver((entries) => {
      for (const { isIntersecting, target, boundingClientRect } of entries) {
        if (!isIntersecting && boundingClientRect.top >= innerHeight) wait(target);
      }
    }, { rootMargin: `${ABOVE} 0px 0px 0px` });
    for (const part of document.querySelectorAll('.mix, .show h2, .show .film, .show dl, .choices h2, .choices dl > div, .halves, .get')) {
      if (part.getBoundingClientRect().top > innerHeight * LINE) wait(part);
      arrive.observe(part);
      leave.observe(part);
    }
  }
}
