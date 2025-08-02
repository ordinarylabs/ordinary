// generated
declare namespace Ordinary {

interface Claims {
  user: number[],
  role: number,
}


interface Params {
 post_uuid: number[],
 body: string,
}


interface SendPost {
  title: string,
  body: string,
  userId: number,
}


interface RecvPost {
 title: string,
 body: string,
 userId: number,
 id: number,
}


interface WriteComment {
  reference: number[],
  body: string,
  author: number[],
}

    function insertCommentModel(comment: Comment): number[];


interface ReadUser {
 username: string,
 display_name: string,
 pronouns: string,
}

interface ReadComment {
 reference: number[],
 body: string,
  author: ReadUser,
}

    function queryCommentModel(field_idx: number, expression: number, value: string): Comment[];


interface PostImage {
 path: string,
 alt: string,
 len: number,
 mime_type: string,
}

interface Post {
 slug: string,
 title: string,
 body: string,
 categories: String[],
 date: number,
 description: string,
 priority: number,
 featured: PostImage,
 uuid: number[],
}

function getPostContent(fieldIdx: number, value: number[]): Post; 
}