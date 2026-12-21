import type { BookAst } from '../types';

export interface EpubIntake {
  manuscript: BookAst;
  artwork: ArtworkInventory;
}

export interface ArtworkInventory {
  cover: string | null;
  image_count: number;
  placement_count: number;
  omissions: Record<string, number>;
  images: { name: string; media_type: string; size_bytes: number }[];
  placements: {
    name: string;
    spine_position: number;
    body_image_position: number;
    alt: string | null;
    source_caption?: string;
  }[];
}
