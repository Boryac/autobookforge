export type StarterCategory = 'novel' | 'textbook' | 'academic' | 'children' | 'poetry' | 'script';

export interface StarterForm {
  slug: string;
  title: string;
  author?: string;
  language?: string;
  category: StarterCategory;
}
export interface StarterPreview {
  confirmation_id: number;
  folder: string;
  title: string;
  category: StarterCategory;
  template: string;
}
export interface StarterReceipt {
  bookfile: string;
  chapters: string[];
  open_confirmation_id: number;
  registered: false;
  opened_in_studio: false;
}
