// The language that was picked, the copy buttons, the contents of the documentation, and the F8 key.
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

  const reel = document.querySelector('.reel');
  if (reel) {
    const hero = document.querySelector('.hero');
    const video = reel.querySelector('video');
    const canvas = reel.querySelector('canvas');
    const key = hero.querySelector('.key');
    const invite = hero.querySelector('.invite');
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (matchMedia('(hover: none)').matches) invite.textContent = reel.dataset.touch;
    if (still) video.pause();

    // The page does what the app does: it always holds the last seconds in memory, and nothing else.
    const EVERY = 110;
    const KEPT = 64;
    const frames = [];
    const hold = () => {
      if (video.paused || video.readyState < 2 || hero.classList.contains('rewinding') || document.hidden) return;
      const frame = frames.length === KEPT ? frames.shift() : Object.assign(document.createElement('canvas'), { width: 640, height: 360 });
      frame.getContext('2d').drawImage(video, 0, 0, 640, 360);
      frames.push(frame);
    };
    setInterval(hold, EVERY);
    new IntersectionObserver(([seen]) => {
      if (seen.isIntersecting && !still) video.play().catch(() => {});
      else video.pause();
    }).observe(reel);

    // The two notes of the app, from engine/src/sound.rs.
    let audio;
    const chime = () => {
      try {
        audio ??= new AudioContext();
        audio.resume();
        let at = audio.currentTime + 0.02;
        for (const [frequency, seconds] of [[659.3, 0.09], [987.8, 0.22]]) {
          const [note, volume] = [audio.createOscillator(), audio.createGain()];
          note.frequency.value = frequency;
          volume.gain.setValueAtTime(0, at);
          volume.gain.linearRampToValueAtTime(0.2, at + 0.005);
          volume.gain.exponentialRampToValueAtTime(0.001, at + seconds);
          note.connect(volume).connect(audio.destination);
          note.start(at);
          note.stop(at + seconds);
          at += seconds;
        }
      } catch {}
    };

    /** The held pictures backwards, torn sideways like the speed cuts of the logo. */
    const rewind = (done) => {
      const context = canvas.getContext('2d');
      const began = performance.now();
      const LASTS = 850;
      const draw = (now) => {
        const progress = Math.min(1, (now - began) / LASTS);
        const eased = progress < 0.5 ? 2 * progress * progress : 1 - 2 * (1 - progress) ** 2;
        const frame = frames[Math.round((1 - eased) * (frames.length - 1))];
        const force = Math.sin(progress * Math.PI) * 62;
        for (let y = 0; y < 360; ) {
          const height = Math.min(360 - y, 7 + Math.random() * 45);
          const shift = Math.random() < 0.45 ? -Math.random() * force : 0;
          context.drawImage(frame, 0, y, 640, height, shift, y, 640, height);
          if (shift) context.drawImage(frame, 0, y, 640, height, shift + 640, y, 640, height);
          y += height;
        }
        if (progress < 1) requestAnimationFrame(draw);
        else done();
      };
      requestAnimationFrame(draw);
    };

    /** The picture of the key press, as sharp as the video. */
    const photograph = () => {
      const photo = Object.assign(document.createElement('canvas'), { width: video.videoWidth, height: video.videoHeight });
      photo.getContext('2d').drawImage(video, 0, 0);
      return photo;
    };

    const land = (picture) => {
      const slice = document.createElement('div');
      slice.className = 'slice new';
      const inside = slice.appendChild(document.createElement('div'));
      inside.style.backgroundImage = `url(${picture ? picture.toDataURL('image/jpeg', 0.9) : video.poster})`;
      reel.querySelector('.live').before(slice);
      const oldest = reel.querySelector('.slice:not(.old)');
      oldest.classList.add('old');
      setTimeout(() => oldest.remove(), still ? 0 : 520);
      hero.classList.remove('rewinding');
      invite.textContent = reel.dataset.saved;
      setTimeout(() => hero.classList.remove('saved'), 900);
    };

    const save = () => {
      if (hero.classList.contains('saved')) return;
      chime();
      hero.classList.add('saved');
      const photo = video.readyState < 2 ? null : photograph();
      if (still || frames.length < 8) return land(photo);
      hero.classList.add('rewinding');
      rewind(() => land(photo));
    };
    key.addEventListener('click', save);
    addEventListener('keydown', (event) => {
      if (event.key !== 'F8' || event.repeat) return;
      event.preventDefault();
      key.classList.add('down');
      setTimeout(() => key.classList.remove('down'), 160);
      save();
    });
  }
}
