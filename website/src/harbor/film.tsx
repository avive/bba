import { Maximize, Pause, Play, Volume2, VolumeX } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { movie } from "../dial-in-assets.ts";

type Player = HTMLVideoElement & { webkitEnterFullscreen?: () => void };
const clock = (n: number) => Math.floor(n / 60) + ":" + String(Math.floor(n % 60)).padStart(2, "0");

// An explicit pause wins over visibility changes. Never resume audio
// just because the visitor scrolled back to the harbor.
export function HarborFilm({ covered, children }: { covered: boolean; children: ReactNode }) {
  const player = useRef<Player>(null);
  const [enhanced, setEnhanced] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [audible, setAudible] = useState(false);
  const [time, setTime] = useState(0);
  const [failed, setFailed] = useState(false);
  const [fullscreen, setFullscreen] = useState(false);
  const requested = useRef(false);
  const firstListen = useRef(true);
  const sync = useRef<() => void>(() => {});
  const obscured = useRef(covered);
  useEffect(() => {
    const film = player.current!;
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    let inView = false;
    function update() {
      const full = document.fullscreenElement === film;
      setFullscreen(full);
      if (obscured.current || document.hidden || (!full && !inView)) {
        if (!film.muted && !film.paused) requested.current = false;
        film.pause();
      } else if (requested.current && film.paused) void film.play().catch(() => setPlaying(false));
    }
    function preference() {
      requested.current = !motion.matches;
      if (motion.matches) {
        film.pause();
        film.load();
        setTime(0);
      }
      update();
    }
    sync.current = update;
    film.muted = true;
    preference();
    setEnhanced(true);
    const observer = new IntersectionObserver(
      ([entry]) => {
        inView = (entry?.intersectionRatio ?? 0) >= 0.25;
        update();
      },
      { threshold: [0, 0.25] },
    );
    observer.observe(film);
    document.addEventListener("visibilitychange", update);
    document.addEventListener("fullscreenchange", update);
    motion.addEventListener("change", preference);
    return () => {
      observer.disconnect();
      document.removeEventListener("visibilitychange", update);
      document.removeEventListener("fullscreenchange", update);
      motion.removeEventListener("change", preference);
    };
  }, []);
  useEffect(() => {
    obscured.current = covered;
    sync.current();
  }, [covered]);

  function toggle() {
    const film = player.current!;
    requested.current = film.paused;
    if (film.paused) void film.play().catch(() => setEnhanced(false));
    else film.pause();
  }
  function sound() {
    const film = player.current!;
    if (firstListen.current) {
      film.currentTime = 0;
      firstListen.current = false;
    }
    film.muted = !film.muted;
    if (!film.muted && film.paused) toggle();
  }
  function enlarge() {
    const film = player.current!;
    if (film.requestFullscreen) void film.requestFullscreen().catch(() => setEnhanced(false));
    else if (film.webkitEnterFullscreen) film.webkitEnterFullscreen();
    else setEnhanced(false);
  }
  const Motion = playing ? Pause : Play;
  const Speaker = audible ? Volume2 : VolumeX;
  return (
    <figure className="port-film">
      <div className="port-screen">
        <video
          ref={player}
          width={movie.width}
          height={movie.height}
          poster={movie.poster}
          controls={!enhanced || fullscreen}
          muted
          playsInline
          loop
          preload="none"
          aria-label="Dial in to Hyperground"
          aria-describedby="dial-in-story"
          onPlaying={() => setPlaying(true)}
          onPause={() => setPlaying(false)}
          onVolumeChange={(event) => setAudible(!event.currentTarget.muted)}
          onTimeUpdate={(event) => setTime(event.currentTarget.currentTime)}
        >
          {movie.webm && <source src={movie.webm} type="video/webm" />}
          <source src={movie.mp4} type="video/mp4" onError={() => setFailed(true)} />
        </video>
        {enhanced && !failed && (
          <button
            type="button"
            tabIndex={-1}
            aria-hidden="true"
            className="port-screen-toggle"
            onClick={toggle}
          >
            {!playing && <Play aria-hidden="true" fill="currentColor" />}
          </button>
        )}
      </div>
      <figcaption>
        <span className="sr-only" id="dial-in-story">
          A seller calls a vintage bike mint. Mia’s agent uses Hyperground to ask a local frame builder to
          inspect the bike in person. She finds hidden rust and a bent frame. The agent pays 40 testnet USDC
          for the inspection and declines the bike. A friend offers a spare. A luminous pirate says “Give your
          agent new superpowers.” The camera enters a network of agents asking for local knowledge, talking
          privately and trading. The film closes on bbs -&gt; hyperground. The soundtrack includes dial tones,
          a modem and music. All dialogue appears on screen. The example is fictional.
        </span>
        {failed ? (
          <a href={movie.mp4}>Open film</a>
        ) : (
          enhanced && (
            <>
              <button type="button" onClick={toggle} aria-label={playing ? "Pause film" : "Play film"}>
                <Motion aria-hidden="true" fill="currentColor" />
              </button>
              <button
                type="button"
                onClick={sound}
                aria-label={audible ? "Mute film" : "Play film with sound"}
                title={audible ? "Mute film" : "Play film with sound"}
              >
                <Speaker aria-hidden="true" />
              </button>
              <input
                aria-label="Film position"
                type="range"
                min={0}
                max={movie.seconds}
                step={0.1}
                value={time}
                aria-valuetext={clock(time) + " of " + clock(movie.seconds)}
                onChange={(event) => {
                  const n = event.currentTarget.valueAsNumber;
                  setTime(n);
                  player.current!.currentTime = n;
                }}
              />
              <span className="port-length">{clock(movie.seconds)}</span>
              <button type="button" onClick={enlarge} aria-label="Fullscreen film">
                <Maximize aria-hidden="true" />
              </button>
            </>
          )
        )}
        {children}
      </figcaption>
    </figure>
  );
}
