import { Composition } from "remotion";
import { Film } from "./film";
import { FPS, TOTAL } from "./timeline";

export const RemotionRoot = () => <Composition component={Film} durationInFrames={TOTAL} fps={FPS} height={1080} id="Snapix" width={1920} />;
