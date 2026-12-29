// The language that was picked, the copy buttons, the contents of the documentation, the films and what comes in.
{
  const remember = (name, value) => {
    try {
      localStorage[name] = value;
    } catch {}
  };

  // The language is picked in a dialog. Its links are real ones, and keep the place in the page.
  const dialog = document.querySelector('.languages');
  const opener = document.querySelector('.language');
  opener.hidden = false;
  opener.addEventListener('click', () => dialog.showModal());
  dialog.addEventListener('click', (event) => {
    const link = event.target.closest('a');
    if (link) {
      remember('language', link.dataset.language);
      if (link.matches('[aria-current]')) event.preventDefault();
      else link.hash = location.hash;
    }
    // Outside of the box, the click lands on the dialog itself.
    const box = dialog.getBoundingClientRect();
    const outside = event.target === dialog && (event.clientX < box.left || event.clientX > box.right || event.clientY < box.top || event.clientY > box.bottom);
    if (outside || link?.matches('[aria-current]')) dialog.close();
  });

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

  // The moments of the page each play once, when most of the part can be seen, from above or
  // from below. Without this script, everything is in its place.
  if (!still) {
    const watch = new IntersectionObserver((entries) => {
      for (const { target, intersectionRatio, intersectionRect } of entries) {
        if (intersectionRatio < 0.9 && intersectionRect.height < innerHeight * 0.45) continue;
        watch.unobserve(target);
        (target.closest('.mix') ?? target).classList.replace('waiting', 'seen');
      }
    }, { threshold: Array.from({ length: 21 }, (_, index) => index / 20) });
    for (const part of document.querySelectorAll('.mix, .choices dl, .last')) {
      part.classList.add('waiting');
      // The white panel is the one that gets uncovered.
      watch.observe(part.matches('.mix') ? part.children[1] : part);
    }
  }
}
